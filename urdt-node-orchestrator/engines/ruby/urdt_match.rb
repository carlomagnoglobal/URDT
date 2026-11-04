#!/usr/bin/env ruby
# frozen_string_literal: true
# Ruby (Onigmo) regex engine for URDT, run as a persistent helper.
#
# Protocol: writes {"ready":true} once started, then reads one JSON request per
# line on stdin and writes one JSON reply per line on stdout:
#   {"pattern","flags","target","timeoutMs"} -> {"isValid","error","matches","truncated"}
# Ruby's /m means "dot matches newline"; its ^ and $ are always line-based.
# The time limit uses Regexp's own timeout (Ruby 3.2+), so a runaway match
# fails cleanly and this process keeps running.
require 'json'

MAX_MATCHES = 10_000

def invalid(message, timed_out: false)
  # Onigmo reports no error position, so index is null.
  { isValid: false, error: { message: message, index: nil }, matches: [], truncated: false, timedOut: timed_out }
end

def handle(request)
  pattern = request.fetch('pattern')
  target = request.fetch('target')
  timeout_ms = request.fetch('timeoutMs', 200)

  options = 0
  request.fetch('flags', '').each_char do |flag|
    case flag
    when 'i' then options |= Regexp::IGNORECASE
    when 's' then options |= Regexp::MULTILINE
    when 'x' then options |= Regexp::EXTENDED
    end
  end

  begin
    regex = Regexp.new(pattern, options, timeout: timeout_ms / 1000.0)
  rescue RegexpError => e
    return invalid(e.message)
  end

  names = regex.names
  matches = []
  truncated = false
  position = 0
  begin
    while (m = regex.match(target, position))
      if matches.size == MAX_MATCHES
        truncated = true
        break
      end
      # Ruby counts characters; convert the prefix to UTF-16 code units.
      index = m.pre_match.encode('UTF-16LE').bytesize / 2
      groups = names.to_h { |name| [name, m[name]] }
      matches << { value: m[0], index: index, groups: groups }
      position = m.end(0)
      position += 1 if m.end(0) == m.begin(0)
      break if position > target.length
    end
  rescue Regexp::TimeoutError
    return invalid("execution exceeded #{timeout_ms}ms (possible catastrophic backtracking)", timed_out: true)
  end

  { isValid: true, error: nil, matches: matches, truncated: truncated }
end

# The protocol is UTF-8. Without a locale (LANG unset), Ruby would read stdin as
# US-ASCII and fail on the first non-ASCII character.
$stdin.set_encoding(Encoding::UTF_8)
$stdout.set_encoding(Encoding::UTF_8)
$stdout.sync = true
puts JSON.generate(ready: true)
$stdin.each_line do |line|
  next if line.strip.empty?

  reply = begin
    JSON.generate(handle(JSON.parse(line)))
  rescue StandardError => e
    JSON.generate(invalid("helper error: #{e.message}".scrub))
  end
  puts reply
end
