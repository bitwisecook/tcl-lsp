cd /var/tmp
H=0123456789abcdef0123456789abcdef
P(){ f=$1; shift; for n in tl228_rp tl228_nosuch tl228_rmon; do r=$(tmsh create saas bd profile tl228_s "$@" $f $n 2>&1 | head -2 | tr '\n' ' '); [ -z "$r" ] && [ $n = tl228_rp ] && r="ok; del: $(tmsh delete ltm pool tl228_rp 2>&1)"; echo "$f $n -> ${r:-ok}" | cut -c1-240; tmsh delete saas bd profile tl228_s 2>/dev/null; done; }
B="application-id $H tenant-id tenant-example-1 api-key $H ssl-profile serverssl protected-endpoints add { e1 { host a.example.test endpoint /x post enabled } }"
P shape-protection-pool $B; P proxy-pool $B shape-protection-pool tl228_rp; P mobile-shape-protection-pool $B shape-protection-pool tl228_rp
for i in $(seq 1 20); do r=$(tmsh modify sys provision fps level minimum 2>&1); [ -z "$r" ] && break; sleep 4; done; echo "fps: ${r:-ok}"; sleep 2
for n in tl228_rp tl228_nosuch tl228_rmon; do r=$(tmsh create security anti-fraud profile tl228_af rules add { server-side-missing-components { action route pool $n } } 2>&1 | tr '\n' ' '); echo "rule pool $n -> $r | $(tmsh list security anti-fraud profile tl228_af rules 2>/dev/null | grep pool)"; [ $n = tl228_rp ] && echo "del: $(tmsh delete ltm pool tl228_rp 2>&1)"; tmsh delete security anti-fraud profile tl228_af 2>/dev/null; tmsh list ltm pool tl228_rp >/dev/null 2>&1 || tmsh create ltm pool tl228_rp; done
