#!/usr/bin/perl
# lists every shipped identity by type and counts the ones the unit lists
use strict; my (%t,%n);
my @f; for my $l (qw(base high wide)){ open my $h,"/usr/share/defaults/system_files_$l"; while(<$h>){ chomp; next if /^#/||!/\S/; push @f,$_ } }
for my $f (@f){ open my $h,$f or next; while(<$h>){ next unless /^((?:cli|cm|sys|net|ltm|gtm|apm|asm|pem|security|auth|analytics|api-protection|ilx|saas|wom)\s.+?)\s*(\{.*)?$/ && /^(.+?)\s*(\{|$)/; my $s=$1; $s=~s/\\//g; my @w; push @w, defined $1?$1:$2 while $s=~/"([^"]*)"|(\S+)/g; next if @w<3; my $name=pop @w; $name="/Common/$name" unless $name=~m{^/}; $t{"@w"}{$name}=1 } }
my($a,$m)=(0,0);
for my $k (sort keys %t){ my $o=`tmsh -q list $k one-line 2>&1`; my $c=0; my @miss; my %l; for(split /\n/,$o){ if(/^\Q$k\E\s+(?:"([^"]+)"|(\S+))/){ my $x=defined $1?$1:$2; $x="/Common/$x" unless $x=~m{^/}; $l{$x}=1 } } for my $x (keys %{$t{$k}}){ $l{$x}?$c++:push @miss,$x } $a+=$c; $m+=@miss; if(@miss){ my ($e)=$o=~/((?:Syntax )?[Ee]rror[^\n]*|not (?:provisioned|found)[^\n]*)/; $e||=''; print "$k: shipped ".(scalar keys %{$t{$k}})." listed $c missing ".@miss." [".substr($e,0,70)."] ".join(' ',@miss[0..($#miss>3?3:$#miss)])."\n" } }
print "TOTAL listed $a missing $m\n";
