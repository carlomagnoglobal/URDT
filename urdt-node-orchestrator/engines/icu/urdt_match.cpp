// ICU regex engine for URDT (uregex, the C API of ICU's RegexPattern), run as a
// persistent helper. ICU is the regex of MySQL 8, Swift's NSRegularExpression,
// R's stringi and Android. Built by `urdt build-engines` with g++ and libicu.
//
// Protocol: writes {"ready":true,"version":…} once started, then reads one JSON
// request per line on stdin and writes one JSON reply per line on stdout:
//   {"pattern","flags","target","timeoutMs"} -> {"isValid","error","matches","truncated","timedOut"?}
//
// ICU works in UTF-16, so match indexes and error offsets are already in the
// units URDT reports. The time limit is ICU's own: a match callback stops the
// match at the deadline, and the helper keeps running.
#include <unicode/uregex.h>
#include <unicode/ustring.h>
#include <unicode/uversion.h>

#include <cctype>
#include <chrono>
#include <cstdio>
#include <iostream>
#include <string>
#include <vector>

namespace {

constexpr int kMaxMatches = 10000;
using Clock = std::chrono::steady_clock;

// ---- UTF-8 <-> UTF-16 --------------------------------------------------

std::u16string to_utf16(const std::string& s) {
  UErrorCode status = U_ZERO_ERROR;
  int32_t length = 0;
  u_strFromUTF8(nullptr, 0, &length, s.data(), int32_t(s.size()), &status);
  std::u16string out(size_t(length), u'\0');
  status = U_ZERO_ERROR;
  u_strFromUTF8(reinterpret_cast<UChar*>(out.data()), length, nullptr, s.data(), int32_t(s.size()), &status);
  return out;
}

std::string to_utf8(const UChar* s, int32_t length) {
  UErrorCode status = U_ZERO_ERROR;
  int32_t bytes = 0;
  u_strToUTF8(nullptr, 0, &bytes, s, length, &status);
  std::string out(size_t(bytes), '\0');
  status = U_ZERO_ERROR;
  u_strToUTF8(out.data(), bytes, nullptr, s, length, &status);
  return out;
}

void encode_into(std::string& out, char32_t cp) {
  if (cp < 0x80) out += char(cp);
  else if (cp < 0x800) { out += char(0xc0 | (cp >> 6)); out += char(0x80 | (cp & 0x3f)); }
  else if (cp < 0x10000) { out += char(0xe0 | (cp >> 12)); out += char(0x80 | ((cp >> 6) & 0x3f)); out += char(0x80 | (cp & 0x3f)); }
  else { out += char(0xf0 | (cp >> 18)); out += char(0x80 | ((cp >> 12) & 0x3f)); out += char(0x80 | ((cp >> 6) & 0x3f)); out += char(0x80 | (cp & 0x3f)); }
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
  long timeout_ms = 200;
};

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
      } else if (key == "timeoutMs") {
        ws();
        size_t start = i_;
        while (i_ < s_.size() && std::isdigit(static_cast<unsigned char>(s_[i_]))) ++i_;
        if (i_ == start) return false;
        r.timeout_ms = std::stol(s_.substr(start, i_ - start));
      } else if (!skip_value()) {
        return false;
      }
    } while (eat(','));
    return eat('}');
  }

 private:
  void ws() { while (i_ < s_.size() && std::isspace(static_cast<unsigned char>(s_[i_]))) ++i_; }
  bool eat(char c) { ws(); if (i_ < s_.size() && s_[i_] == c) { ++i_; return true; } return false; }

  // Strings, numbers, null, and arrays of those.
  bool skip_value() {
    ws();
    if (i_ < s_.size() && s_[i_] == '"') { std::string ignored; return string(ignored); }
    if (eat('[')) {
      if (eat(']')) return true;
      do { if (!skip_value()) return false; } while (eat(','));
      return eat(']');
    }
    size_t start = i_;
    while (i_ < s_.size() && s_[i_] != ',' && s_[i_] != '}' && s_[i_] != ']') ++i_;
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

// ---- named groups ------------------------------------------------------

// Names of (?<name>…) groups, in pattern order. ICU can map a name to its
// number but cannot list them, so the pattern is scanned: escapes and sets
// (which ICU lets nest) are skipped.
std::vector<std::string> group_names(const std::string& p) {
  std::vector<std::string> names;
  int set_depth = 0;
  bool quoted = false;  // inside \Q…\E
  for (size_t i = 0; i < p.size(); ++i) {
    if (quoted) {
      if (p.compare(i, 2, "\\E") == 0) { quoted = false; ++i; }
      continue;
    }
    char c = p[i];
    if (c == '\\') {
      if (p.compare(i, 2, "\\Q") == 0) quoted = true;
      ++i;
      continue;
    }
    if (c == '[') { ++set_depth; continue; }
    if (c == ']' && set_depth > 0) { --set_depth; continue; }
    if (set_depth > 0) continue;
    if (p.compare(i, 3, "(?<") == 0 && i + 3 < p.size() && std::isalpha(static_cast<unsigned char>(p[i + 3]))) {
      size_t end = p.find('>', i + 3);
      if (end != std::string::npos) names.push_back(p.substr(i + 3, end - i - 3));
    }
  }
  return names;
}

// ---- matching ----------------------------------------------------------

std::string invalid(const std::string& message, const std::string& index = "null", bool timed_out = false) {
  return "{\"isValid\":false,\"error\":{\"message\":" + quote(message) + ",\"index\":" + index +
         "},\"matches\":[],\"truncated\":false" + (timed_out ? ",\"timedOut\":true" : "") + "}";
}

// ICU calls this every few thousand steps; returning false stops the match.
UBool U_CALLCONV before_deadline(const void* context, int32_t) {
  return Clock::now() < *static_cast<const Clock::time_point*>(context);
}

std::string handle(const Request& req) {
  uint32_t flags = 0;
  for (char f : req.flags) {
    if (f == 'i') flags |= UREGEX_CASE_INSENSITIVE;
    if (f == 'm') flags |= UREGEX_MULTILINE;
    if (f == 's') flags |= UREGEX_DOTALL;
    if (f == 'x') flags |= UREGEX_COMMENTS;
  }
  const std::u16string pattern = to_utf16(req.pattern);
  UParseError where{};
  UErrorCode status = U_ZERO_ERROR;
  URegularExpression* re = uregex_open(reinterpret_cast<const UChar*>(pattern.data()), int32_t(pattern.size()), flags, &where, &status);
  if (U_FAILURE(status)) {
    // UParseError.offset counts UTF-16 units from the start of the pattern.
    const bool located = where.offset >= 0 && where.offset <= int32_t(pattern.size());
    return invalid(u_errorName(status), located ? std::to_string(where.offset) : "null");
  }

  const auto deadline = Clock::now() + std::chrono::milliseconds(req.timeout_ms > 0 ? req.timeout_ms : 200);
  uregex_setMatchCallback(re, before_deadline, &deadline, &status);
  const std::u16string target = to_utf16(req.target);
  const auto* text = reinterpret_cast<const UChar*>(target.data());
  uregex_setText(re, text, int32_t(target.size()), &status);

  std::vector<std::pair<std::string, int32_t>> named;
  for (const auto& name : group_names(req.pattern)) {
    UErrorCode s = U_ZERO_ERROR;
    const std::u16string wide = to_utf16(name);
    int32_t number = uregex_groupNumberFromName(re, reinterpret_cast<const UChar*>(wide.data()), int32_t(wide.size()), &s);
    if (U_SUCCESS(s)) named.emplace_back(name, number);
  }

  std::string matches = "[";
  int count = 0;
  bool truncated = false;
  while (uregex_findNext(re, &status)) {
    if (count == kMaxMatches) { truncated = true; break; }
    const int32_t start = uregex_start(re, 0, &status);
    const int32_t end = uregex_end(re, 0, &status);
    std::string groups = "{";
    for (size_t g = 0; g < named.size(); ++g) {
      const int32_t gs = uregex_start(re, named[g].second, &status);
      const int32_t ge = uregex_end(re, named[g].second, &status);
      groups += (g ? "," : "") + quote(named[g].first) + ":" + (gs < 0 ? "null" : quote(to_utf8(text + gs, ge - gs)));
    }
    groups += "}";
    matches += std::string(count ? "," : "") + "{\"value\":" + quote(to_utf8(text + start, end - start)) +
               ",\"index\":" + std::to_string(start) + ",\"groups\":" + groups + "}";
    ++count;
  }
  const UErrorCode final_status = status;
  uregex_close(re);
  if (final_status == U_REGEX_STOPPED_BY_CALLER) {
    return invalid("execution exceeded " + std::to_string(req.timeout_ms) + "ms (possible catastrophic backtracking)", "null", true);
  }
  if (U_FAILURE(final_status)) return invalid(u_errorName(final_status));
  return "{\"isValid\":true,\"error\":null,\"matches\":" + matches + "],\"truncated\":" + (truncated ? "true" : "false") + "}";
}

}  // namespace

int main() {
  std::ios::sync_with_stdio(false);
  UVersionInfo version;
  u_getVersion(version);
  char text[U_MAX_VERSION_STRING_LENGTH];
  u_versionToString(version, text);
  std::cout << "{\"ready\":true,\"version\":\"ICU " << text << "\"}\n" << std::flush;
  std::string line;
  while (std::getline(std::cin, line)) {
    if (line.find_first_not_of(" \t\r") == std::string::npos) continue;
    Request req;
    Parser parser(line);
    std::cout << (parser.request(req) ? handle(req) : invalid("helper error: malformed request")) << '\n' << std::flush;
  }
  return 0;
}
