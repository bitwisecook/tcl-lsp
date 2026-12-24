cd /var/tmp; W(){ for i in $(seq 1 14); do [ "$(cat /var/prompt/ps1)" = Active ] && tmsh list sys provision ltm >/dev/null 2>&1 && return; sleep 3; done; }
tmsh load sys config merge file /var/tmp/r.conf 2>&1 | tail -1; tmsh list ltm rule tl228_ar 2>&1 | head -2
H=0123456789abcdef0123456789abcdef
P(){ f=$1; shift; for n in tl228_rp tl228_nosuch tl228_rmon; do r=$(tmsh create saas bd profile tl228_s "$@" $f $n 2>&1 | head -2 | tr '\n' ' '); [ -z "$r" ] && [ $n = tl228_rp ] && r="ok; del: $(tmsh delete ltm pool tl228_rp 2>&1)"; echo "$f $n -> ${r:-ok}" | cut -c1-240; tmsh delete saas bd profile tl228_s 2>/dev/null; done; }
B="application-id $H tenant-id tenant-example-1 api-key x1 protected-endpoints add { e1 { host a.example.test endpoint /x post enabled } }"
P shape-protection-pool $B; P proxy-pool $B shape-protection-pool tl228_rp; P mobile-shape-protection-pool $B shape-protection-pool tl228_rp
echo "## auth parents"; for n in tl228_ah tl228_nosuch tl228_rp; do echo "modify radius rule $n: $(tmsh modify ltm auth profile radius rule $n 2>&1)"; done; tmsh list ltm auth profile radius | grep rule; echo "del rule in use: $(tmsh delete ltm rule tl228_ah 2>&1)"
for k in ssl-ocsp ssl-crldp ssl-cc-ldap tacacs kerberos-delegation; do echo "auth $k: $(tmsh create ltm auth $k tl228_k 2>&1 | head -1)"; done
W; tmsh modify sys provision avr level minimum 2>&1; tmsh modify sys provision fps level minimum 2>&1; sleep 4; tmsh list sys provision one-line | grep level; cat /var/prompt/ps1
