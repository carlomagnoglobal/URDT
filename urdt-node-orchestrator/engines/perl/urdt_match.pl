#!/usr/bin/env perl
# Perl regular expression engine for URDT, run as a persistent helper.
#
# Protocol: writes {"ready":true} once started, then reads one JSON request per
# line on stdin and writes one JSON reply per line on stdout:
#   {"pattern","flags","target","timeoutMs"} -> {"isValid","error","matches","truncated"}
# Indexes are UTF-16 code units so they match JavaScript and .NET.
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

sub invalid {
    my ($message) = @_;
    return {
        isValid   => JSON::PP::false,
        error     => { message => $message, index => 0 },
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
        return invalid($message);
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
