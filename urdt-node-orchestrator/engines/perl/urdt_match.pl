#!/usr/bin/env perl
# Perl regular expression engine for URDT.
# Reads one JSON request on stdin, writes one JSON reply on stdout.
# Protocol: {"pattern","flags","target"} -> {"isValid","error","matches","truncated"}
# Indexes are UTF-16 code units so they match JavaScript and .NET.
use strict;
use warnings;
use JSON::PP;
use Encode ();

my $MAX_MATCHES = 10_000;

my $request = JSON::PP->new->utf8->decode(do { local $/; <STDIN> });
my $pattern = $request->{pattern};
my $target  = $request->{target};

# Only the four supported letters can reach the eval string below.
my $mods = join '', grep { index($request->{flags}, $_) >= 0 } qw(i m s x);

# The pattern is never interpolated into code: it is a variable read at run time,
# so its contents are treated as a regex and nothing else.
my $regex = eval "qr/\$pattern/$mods";
if (!defined $regex) {
    my $message = $@ || 'invalid pattern';
    $message =~ s/\s+at \(eval \d+\).*\z//s;
    print JSON::PP->new->ascii->encode({
        isValid => JSON::PP::false,
        error   => { message => $message, index => 0 },
        matches => [],
        truncated => JSON::PP::false,
    });
    exit 0;
}

my @matches;
my $truncated = 0;
while ($target =~ /$regex/g) {
    if (@matches == $MAX_MATCHES) {
        $truncated = 1;
        last;
    }
    my ($start, $end) = ($-[0], $+[0]);
    # Perl offsets are characters; convert the prefix to UTF-16 code units.
    my $utf16_index = length(Encode::encode('UTF-16LE', substr($target, 0, $start))) / 2;
    my %groups = map { $_ => $+{$_} } sort keys %-;
    push @matches, {
        value  => substr($target, $start, $end - $start),
        index  => $utf16_index,
        groups => \%groups,
    };
}

print JSON::PP->new->ascii->encode({
    isValid   => JSON::PP::true,
    error     => undef,
    matches   => \@matches,
    truncated => $truncated ? JSON::PP::true : JSON::PP::false,
});
