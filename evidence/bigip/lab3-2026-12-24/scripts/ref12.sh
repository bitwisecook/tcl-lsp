cd /var/tmp
echo "base compliance subscription yes: $(awk '/^security protocol-inspection compliance /{f=$4} f&&/^ *subscription yes/{print f} /^}/{f=0}' /usr/share/defaults/ips_base.conf | wc -l)"
for p in dns-acceleration traffic-acceleration; do tmsh create ltm virtual tl228_pk destination 192.0.2.235:99 profiles add { $p } 2>&1; done
echo "## auth"; tmsh create ltm rule tl228_ar when RULE_INIT { } 2>&1 | head -1; printf 'ltm rule tl228_ar {\nwhen RULE_INIT { }\n}\nltm rule tl228_ah {\nwhen CLIENT_ACCEPTED { }\n}\n' > r.conf; tmsh load sys config merge file /var/tmp/r.conf 2>&1 | tail -1
tmsh list ltm auth profile 2>&1 | head -12; tmsh list ltm auth 2>&1 | head -8
tmsh create ltm auth ldap tl228_ld servers add { 192.0.2.80 } 2>&1; tmsh create ltm auth radius-server tl228_rs server 192.0.2.80 secret x 2>&1; tmsh create ltm auth radius tl228_ra servers add { tl228_rs } 2>&1
for n in tl228_ar tl228_nosuch tl228_rp; do echo "auth profile rule $n: $(tmsh create ltm auth profile tl228_ap defaults-from radius configuration tl228_ra rule $n 2>&1)"; tmsh list ltm auth profile tl228_ap 2>/dev/null | grep rule; tmsh delete ltm auth profile tl228_ap 2>/dev/null; done
echo "## fps rule pool"; tmsh help security anti-fraud profile 2>/dev/null | col -b | sed -n 318,346p
echo "## vcmp"; tmsh create vcmp guest tl228_g vlans add { tl228_nosuch } 2>&1 | head -2; tmsh modify sys provision vcmp level dedicated 2>&1 | head -1
echo "## bd"; zcat /usr/share/tmsh/man/man1/saas_bd_profile.1.gz | sed 's/\\-/-/g' | grep -A22 -E '&     protected-endpoints'
