#!/usr/bin/env ruby
# frozen_string_literal: true
# Ruby (Onigmo) regex engine for URDT.
# Reads one JSON request on stdin, writes one JSON reply on stdout.
# Protocol: {"pattern","flags","target"} -> {"isValid","error","matches","truncated"}
# Ruby's /m means "dot matches newline"; its ^ and $ are always line-based.
require 'json'

MAX_MATCHES = 10_000

request = JSON.parse($stdin.read)
pattern = request.fetch('pattern')
target = request.fetch('target')

options = 0
request.fetch('flags', '').each_char do |flag|
  case flag
  when 'i' then options |= Regexp::IGNORECASE
  when 's' then options |= Regexp::MULTILINE
  when 'x' then options |= Regexp::EXTENDED
  end
end

begin
  regex = Regexp.new(pattern, options)
rescue RegexpError => e
  puts JSON.generate(isValid: false, error: { message: e.message, index: 0 }, matches: [], truncated: false)
  exit 0
end

names = regex.names
matches = []
truncated = false
position = 0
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

puts JSON.generate(isValid: true, error: nil, matches: matches, truncated: truncated)
