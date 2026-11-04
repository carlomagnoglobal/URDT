// C++ std::regex engine for URDT (libstdc++, ECMAScript grammar), run as a
// persistent helper. Built by `urdt build-engines` with g++ (C++17).
//
// Protocol: writes {"ready":true,"version":…} once started, then reads one JSON
// request per line on stdin and writes one JSON reply per line on stdout:
//   {"pattern","flags","target","timeoutMs","groupNames"?} -> {"isValid","error","matches","truncated"}
//
// Text is matched as UTF-32 (std::wregex) in the C.UTF-8 locale, so `.` and
// classes see characters, not UTF-8 bytes. Indexes are reported in UTF-16
// units, like every other flavor. std::regex has no named groups: groupNames
// (from the translator) names groups 1, 2, …; null skips one.
//
// libstdc++'s matcher recurses, so matching runs on a thread with a large
// stack. It has no time limit; the orchestrator's watchdog stops runaways.
#include <pthread.h>

#include <cctype>
#include <clocale>
#include <cstdio>
#include <iostream>
#include <locale>
#include <optional>
#include <regex>
#include <string>
#include <vector>

namespace {

constexpr size_t kMaxMatches = 10000;
constexpr size_t kStackBytes = size_t(512) << 20;  // reserved, not committed

// ---- UTF-8 <-> UTF-32 --------------------------------------------------

std::wstring decode(const std::string& s) {
  std::wstring out;
  for (size_t i = 0; i < s.size();) {
    unsigned char c = s[i];
    char32_t cp;
    int len;
    if (c < 0x80) { cp = c; len = 1; }
    else if ((c >> 5) == 6) { cp = c & 0x1f; len = 2; }
    else if ((c >> 4) == 14) { cp = c & 0x0f; len = 3; }
    else { cp = c & 0x07; len = 4; }
    for (int k = 1; k < len && i + k < s.size(); ++k) cp = (cp << 6) | (s[i + k] & 0x3f);
    out.push_back(static_cast<wchar_t>(cp));
    i += len;
  }
  return out;
}

void encode_into(std::string& out, char32_t cp) {
  if (cp < 0x80) out += char(cp);
  else if (cp < 0x800) { out += char(0xc0 | (cp >> 6)); out += char(0x80 | (cp & 0x3f)); }
  else if (cp < 0x10000) { out += char(0xe0 | (cp >> 12)); out += char(0x80 | ((cp >> 6) & 0x3f)); out += char(0x80 | (cp & 0x3f)); }
  else { out += char(0xf0 | (cp >> 18)); out += char(0x80 | ((cp >> 12) & 0x3f)); out += char(0x80 | ((cp >> 6) & 0x3f)); out += char(0x80 | (cp & 0x3f)); }
}

std::string encode(std::wstring::const_iterator from, std::wstring::const_iterator to) {
  std::string out;
  for (auto it = from; it != to; ++it) encode_into(out, static_cast<char32_t>(*it));
  return out;
}

// ---- minimal JSON ------------------------------------------------------

std::string quote(const std::string& s) {
  std::string out = "\"";
  for (unsigned char c : s) {
    switch (c) {
      case '"': out += "\\\""; break;
      case '\\': out += "\\\\"; break;
      case '\n': out += "\\n"; break;
      case '\r': out += "\\r"; break;
      case '\t': out += "\\t"; break;
      default:
        if (c < 0x20) { char buf[8]; std::snprintf(buf, sizeof buf, "\\u%04x", c); out += buf; }
        else out += char(c);
    }
  }
  return out + "\"";
}

struct Request {
  std::string pattern, flags, target;
  std::vector<std::optional<std::string>> group_names;
};

// Parses the request object. Only strings, numbers, null and arrays of those occur.
class Parser {
 public:
  explicit Parser(const std::string& s) : s_(s) {}

  bool request(Request& r) {
    if (!eat('{')) return false;
    if (eat('}')) return true;
    do {
      std::string key;
      if (!string(key) || !eat(':')) return false;
      if (key == "pattern" || key == "flags" || key == "target") {
        std::string value;
        if (!string(value)) return false;
        (key == "pattern" ? r.pattern : key == "flags" ? r.flags : r.target) = value;
      } else if (key == "groupNames") {
        if (!eat('[')) return false;
        if (!eat(']')) {
          do {
            ws();
            if (s_.compare(i_, 4, "null") == 0) { i_ += 4; r.group_names.emplace_back(); continue; }
            std::string name;
            if (!string(name)) return false;
            r.group_names.emplace_back(name);
          } while (eat(','));
          if (!eat(']')) return false;
        }
      } else if (!skip_scalar()) {
        return false;
      }
    } while (eat(','));
    return eat('}');
  }

 private:
  void ws() { while (i_ < s_.size() && std::isspace(static_cast<unsigned char>(s_[i_]))) ++i_; }
  bool eat(char c) { ws(); if (i_ < s_.size() && s_[i_] == c) { ++i_; return true; } return false; }

  bool skip_scalar() {
    ws();
    if (i_ < s_.size() && s_[i_] == '"') { std::string ignored; return string(ignored); }
    size_t start = i_;
    while (i_ < s_.size() && s_[i_] != ',' && s_[i_] != '}') ++i_;
    return i_ > start;
  }

  bool hex4(unsigned& v) {
    if (i_ + 4 > s_.size()) return false;
    v = std::stoul(s_.substr(i_, 4), nullptr, 16);
    i_ += 4;
    return true;
  }

  bool string(std::string& out) {
    if (!eat('"')) return false;
    while (i_ < s_.size()) {
      char c = s_[i_++];
      if (c == '"') return true;
      if (c != '\\') { out += c; continue; }
      if (i_ >= s_.size()) return false;
      char e = s_[i_++];
      switch (e) {
        case 'n': out += '\n'; break;
        case 'r': out += '\r'; break;
        case 't': out += '\t'; break;
        case 'b': out += '\b'; break;
        case 'f': out += '\f'; break;
        case 'u': {
          unsigned hi;
          if (!hex4(hi)) return false;
          char32_t cp = hi;
          if (hi >= 0xd800 && hi < 0xdc00 && s_.compare(i_, 2, "\\u") == 0) {
            i_ += 2;
            unsigned lo;
            if (!hex4(lo)) return false;
            cp = 0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00);
          }
          encode_into(out, cp);
          break;
        }
        default: out += e;  // \" \\ \/
      }
    }
    return false;
  }

  const std::string& s_;
  size_t i_ = 0;
};

// ---- matching ----------------------------------------------------------

size_t utf16_units(std::wstring::const_iterator from, std::wstring::const_iterator to) {
  size_t n = 0;
  for (auto it = from; it != to; ++it) n += static_cast<char32_t>(*it) > 0xffff ? 2 : 1;
  return n;
}

std::string invalid(const std::string& message) {
  return "{\"isValid\":false,\"error\":{\"message\":" + quote(message) +
         ",\"index\":null},\"matches\":[],\"truncated\":false}";
}

std::string handle(const Request& req) {
  auto options = std::regex_constants::ECMAScript;
  for (char f : req.flags) {
    if (f == 'i') options |= std::regex_constants::icase;
    if (f == 'm') options |= std::regex_constants::multiline;
  }
  std::wregex regex;
  try {
    regex.assign(decode(req.pattern), options);
  } catch (const std::regex_error& e) {
    return invalid(e.what());
  }
  const std::wstring target = decode(req.target);
  std::string matches = "[";
  size_t count = 0;
  bool truncated = false;
  try {
    for (std::wsregex_iterator it(target.begin(), target.end(), regex), end; it != end; ++it) {
      if (count == kMaxMatches) { truncated = true; break; }
      const auto& m = *it;
      std::string groups = "{";
      bool first = true;
      for (size_t g = 0; g < req.group_names.size(); ++g) {
        if (!req.group_names[g]) continue;
        groups += (first ? "" : ",") + quote(*req.group_names[g]) + ":";
        first = false;
        groups += (g + 1 < m.size() && m[g + 1].matched) ? quote(encode(m[g + 1].first, m[g + 1].second)) : "null";
      }
      groups += "}";
      matches += std::string(count ? "," : "") + "{\"value\":" + quote(encode(m[0].first, m[0].second)) +
                 ",\"index\":" + std::to_string(utf16_units(target.begin(), m[0].first)) + ",\"groups\":" + groups + "}";
      ++count;
    }
  } catch (const std::regex_error& e) {
    // error_complexity / error_stack: libstdc++ gave up on this match.
    return invalid(e.what());
  }
  return "{\"isValid\":true,\"error\":null,\"matches\":" + matches + "],\"truncated\":" + (truncated ? "true" : "false") + "}";
}

struct Job {
  const Request* request;
  std::string reply;
};

void* run_job(void* arg) {
  auto* job = static_cast<Job*>(arg);
  job->reply = handle(*job->request);
  return nullptr;
}

// Match on a thread with a large stack: libstdc++'s matcher recurses per character.
std::string handle_on_big_stack(const Request& req) {
  Job job{&req, {}};
  pthread_attr_t attr;
  pthread_attr_init(&attr);
  pthread_attr_setstacksize(&attr, kStackBytes);
  pthread_t thread;
  if (pthread_create(&thread, &attr, run_job, &job) != 0) {
    pthread_attr_destroy(&attr);
    return handle(req);
  }
  pthread_join(thread, nullptr);
  pthread_attr_destroy(&attr);
  return job.reply;
}

}  // namespace

int main() {
  std::ios::sync_with_stdio(false);
  // Classes, case folding and \w follow the locale; UTF-8 everywhere.
  if (!std::setlocale(LC_ALL, "C.UTF-8")) std::setlocale(LC_ALL, "en_US.UTF-8");
  try {
    std::locale::global(std::locale(std::setlocale(LC_ALL, nullptr)));
  } catch (...) {
  }
  std::cout << "{\"ready\":true,\"version\":\"libstdc++ (GCC " << __GNUC__ << "." << __GNUC_MINOR__ << ")\"}\n" << std::flush;
  std::string line;
  while (std::getline(std::cin, line)) {
    if (line.find_first_not_of(" \t\r") == std::string::npos) continue;
    Request req;
    Parser parser(line);
    std::string reply = parser.request(req) ? handle_on_big_stack(req) : invalid("helper error: malformed request");
    std::cout << reply << '\n' << std::flush;
  }
  return 0;
}
