cd /var/tmp; ls -l /var/tmp/*.qkview /var/tmp/tl228q* 2>/dev/null; pgrep -af qkview | head -3; tail -2 q.log
nm(){ k="$1"; shift; for n in "$@"; do r=$(tmsh -q list $k "$n" 2>&1 | head -1 | cut -c1-110); echo "$k $n: $r"; done; }
nm "cli script" f5.app_utils; nm "ltm eviction-policy" default-eviction-policy; nm "ltm rule" _sys_https_redirect _sys_auth_ldap; nm "security ssh ciphers" client; nm "sys application apl-script" f5.apl_common; nm "sys application template" f5.http f5.diameter; nm "gtm region" Comcast; nm "security analytics settings"; nm "security http file-type" "*"
nm "security protocol-inspection common-config-compliance-meta" disallowed_apn_entries; nm "security protocol-inspection common-config-service-meta" gtp_interface; nm "security protocol-inspection compliance-enums" enum_10001_RP; nm "security protocol-inspection compliance-map" map_10426; nm "security protocol-inspection service-config-enums" enum_100101_S2B; nm "ilx global-settings"
tmsh list security analytics settings 2>&1 | head -3; tmsh list ilx global-settings 2>&1 | head -4; tmsh list security protocol-inspection compliance-map 2>&1 | head -2;  tmsh list gtm region 2>&1 | head -2; tmsh list ltm rule 2>&1 | head -2
setsid nohup nice qkview -s0 -f tl228z.qkview > /var/tmp/q2.log 2>&1 < /dev/null &
sleep 1
