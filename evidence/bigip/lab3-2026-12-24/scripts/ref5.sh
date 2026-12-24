cd /var/tmp
try(){ printf '%s\n' "$2" > tl228_r.conf; v=$(tmsh load sys config merge file /var/tmp/tl228_r.conf verify 2>&1 | grep -vE '^(Loading|Validating|  /var|$)' | tr '\n' ' ' | cut -c1-260); c=$(tmsh load sys config merge file /var/tmp/tl228_r.conf 2>&1 | grep -vE '^(Loading|  /var|$)' | tr '\n' ' '| cut -c1-260); echo "== $1 | verify: ${v:-ok} | commit: ${c:-ok}"; }
mk(){ m=$1; shift; tmsh create saas $m profile tl228_s "$@" 2>&1 | head -2 | tr '\n' ' ' | cut -c1-230; }
base_ap="customer-id x1"; base_ati="customer-id x1"; base_csd="customer-id x1"; base_bd="application-id x1"
for m in ap-ai ati csd bd; do case $m in ap-ai) b=$base_ap;; ati) b=$base_ati;; csd) b=$base_csd;; bd) b=$base_bd;; esac
for i in 1 2 3 4 5 6 7 8; do r=$(mk $m $b); [ -z "$r" ] && break; echo "$m [$b] $r"; case "$r" in *[Hh]ostname*) b="$b hostname a.example.test";; *[Tt]enant*) b="$b tenant-id x1";; *"ncryption"*) b="$b encryption-key dGVzdA==";; *"API Key"*|*api-key*) b="$b api-key x1";; *"JS Path"*|*js-path*) b="$b js-path /x.js";; *) break;; esac; done; echo "$m final: $b"; tmsh delete saas $m profile tl228_s 2>/dev/null; done
