#!/usr/bin/env perl
# Perl regular expression engine for URDT, run as a persistent helper.
#
# Protocol: writes {"ready":true} once started, then reads one JSON request per
# line on stdin and writes one JSON reply per line on stdout:
#   {"pattern","flags","target","timeoutMs"} -> {"isValid","error","matches","truncated"}
# Indexes are UTF-16 code units so they match JavaScript and .NET. Perl gives no
# numeric error position, so error.index is read from its "<-- HERE" marker
# (null when there is none).
#
# Perl defers signals until a regex finishes, so alarm() cannot stop a runaway
# match. The Node orchestrator enforces the time limit by killing this process
# at the deadline; the next request starts a fresh one.
use strict;
use warnings;
use JSON::PP;
use Encode ();

my $MAX_MATCHES = 10_000;
my $decoder = JSON::PP->new->utf8;
my $encoder = JSON::PP->new->ascii;

sub utf16_len {
    my ($text) = @_;
    return length(Encode::encode('UTF-16LE', $text)) / 2;
}

# "... marked by <-- HERE in m/ab( <-- HERE cd/": the text before the marker is
# the pattern prefix where Perl stopped. Trust it only if it really is a prefix.
sub marker_index {
    my ($message, $pattern) = @_;
    return undef unless $message =~ /marked by <-- HERE in m\/(.*?) <-- HERE /s;
    my $prefix = $1;
    return undef unless substr($pattern, 0, length $prefix) eq $prefix;
    return utf16_len($prefix);
}

sub invalid {
    my ($message, $index) = @_;
    return {
        isValid   => JSON::PP::false,
        error     => { message => $message, index => $index },
        matches   => [],
        truncated => JSON::PP::false,
    };
}

sub handle {
    my ($request) = @_;
    my $pattern = $request->{pattern};
    my $target  = $request->{target};

    # Only the four supported letters can reach the eval string below.
    my $mods = join '', grep { index($request->{flags}, $_) >= 0 } qw(i m s x);

    # The pattern is never interpolated into code: it is a variable read at run
    # time, so its contents are treated as a regex and nothing else.
    my $regex = eval "qr/\$pattern/$mods";
    if (!defined $regex) {
        my $message = $@ || 'invalid pattern';
        $message =~ s/\s+at \(eval \d+\).*\z//s;
        return invalid($message, marker_index($message, $pattern));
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
        my $utf16_index = utf16_len(substr($target, 0, $start));
        my %groups = map { $_ => $+{$_} } sort keys %-;
        push @matches, {
            value  => substr($target, $start, $end - $start),
            index  => $utf16_index,
            groups => \%groups,
        };
    }

    return {
        isValid   => JSON::PP::true,
        error     => undef,
        matches   => \@matches,
        truncated => $truncated ? JSON::PP::true : JSON::PP::false,
    };
}

$| = 1;
print $encoder->encode({ ready => JSON::PP::true }), "\n";
while (my $line = <STDIN>) {
    next unless $line =~ /\S/;
    my $reply = eval { handle($decoder->decode($line)) };
    $reply //= invalid("helper error: " . ($@ || 'unknown'));
    print $encoder->encode($reply), "\n";
}
