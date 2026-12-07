// @generated — do not edit.
//! Strict BIG-IP header compatibility and typed model routes.

use crate::ProfileType;

pub(crate) fn profile_type(subtype: &str) -> ProfileType {
    match subtype {
        "aimcp" => ProfileType::Aimcp,
        "client-ssl" => ProfileType::ClientSsl,
        "diameter" => ProfileType::Diameter,
        "dns" => ProfileType::Dns,
        "fasthttp" => ProfileType::Fasthttp,
        "fastl4" => ProfileType::Fastl4,
        "fix" => ProfileType::Fix,
        "ftp" => ProfileType::Ftp,
        "html" => ProfileType::Html,
        "http" | "http-compression" | "http-proxy-connect" | "http2" | "web-acceleration" => {
            ProfileType::Http
        }
        "json" => ProfileType::Json,
        "mqtt" => ProfileType::Mqtt,
        "one-connect" => ProfileType::OneConnect,
        "radius" => ProfileType::Radius,
        "rewrite" => ProfileType::Rewrite,
        "server-ssl" => ProfileType::ServerSsl,
        "sip" => ProfileType::Sip,
        "sse" => ProfileType::Sse,
        "stream" => ProfileType::Stream,
        "tcp" => ProfileType::Tcp,
        "udp" => ProfileType::Udp,
        "websocket" => ProfileType::Websocket,
        _ => ProfileType::Other,
    }
}

/// Width of a recognised multi-word object type in the strict header parser.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StrictHeaderWidth {
    /// A two-word object type.
    Two,
    /// A three-word object type.
    Three,
    /// A four-word object type.
    Four,
}

/// Test the module-neutral compatibility vocabulary for this header width.
#[must_use]
pub fn strict_header_matches(object_type: &str, width: StrictHeaderWidth) -> bool {
    let words = match width {
        StrictHeaderWidth::Two => TWO_WORD_TYPES,
        StrictHeaderWidth::Three => THREE_WORD_TYPES,
        StrictHeaderWidth::Four => FOUR_WORD_TYPES,
    };
    words.contains(&object_type)
}

type RouteRow<T> = ((&'static str, &'static str), T);

fn route<T: Copy>(rows: &[RouteRow<T>], module: &str, object_type: &str) -> Option<T> {
    let header = (module, object_type);
    let at = rows.binary_search_by(|(key, _)| key.cmp(&header)).ok()?;
    Some(rows[at].1)
}

/// Resolve the parser and destination for a named object.
#[must_use]
pub fn named_route(module: &str, object_type: &str) -> Option<NamedRoute> {
    route(NAMED_ROUTES, module, object_type)
}

/// Resolve the parser and destination for a singleton.
#[must_use]
pub fn singleton_route(module: &str, object_type: &str) -> Option<SingletonRoute> {
    route(SINGLETON_ROUTES, module, object_type)
}

/// Resolve the destination of a minimal object.
#[must_use]
pub fn minimal_placement(module: &str, object_type: &str) -> Option<&'static str> {
    route(MINIMAL_ROUTES, module, object_type)
}

/// Resolve the parser and destination for a rich LTM auth or message-routing object.
#[must_use]
pub fn ltm_route(module: &str, object_type: &str) -> Option<LtmRoute> {
    route(LTM_ROUTES, module, object_type)
}

const TWO_WORD_TYPES: &[&str] = &[
    "aaa active-directory",
    "aaa active-directory-trusted-domains",
    "aaa crldp",
    "aaa endpoint-management-system",
    "aaa f5-mfa-configuration",
    "aaa f5-service-connector",
    "aaa http",
    "aaa http-connector-request",
    "aaa http-connector-transport",
    "aaa kerberos",
    "aaa kerberos-keytab-file",
    "aaa ldap",
    "aaa localdb",
    "aaa oam",
    "aaa oauth-provider",
    "aaa oauth-request",
    "aaa oauth-server",
    "aaa ocsp",
    "aaa okta-connector",
    "aaa radius",
    "aaa saml",
    "aaa saml-idp-automation",
    "aaa saml-idp-connector",
    "aaa securid",
    "aaa tacacsplus",
    "alert lcd",
    "alias private",
    "alias shared",
    "analytics settings",
    "anti-fraud profile",
    "anti-fraud signatures-update",
    "appiq config",
    "application apl-script",
    "application custom-stat",
    "application service",
    "application template",
    "auth crldp-server",
    "auth kerberos-delegation",
    "auth ldap",
    "auth ocsp-responder",
    "auth profile",
    "auth radius",
    "auth radius-server",
    "auth ssl-cc-ldap",
    "auth ssl-crldp",
    "auth ssl-ocsp",
    "auth tacacs",
    "blacklist-publisher category",
    "blacklist-publisher profile",
    "bot-defense profile",
    "bot-defense signature",
    "bot-defense signature-category",
    "bwc policy",
    "bwc priority-group",
    "bwc traffic-group",
    "cipher group",
    "cipher rule",
    "classification application",
    "classification category",
    "classification ce",
    "classification signature-update-schedule",
    "classification url-cat-policy",
    "classification url-category",
    "classification urldb-feed-list",
    "classification urldb-file",
    "client image",
    "clientssl ocsp-stapling-responses",
    "clientssl-proxy cached-certs",
    "cloud-services connector",
    "configuration captcha",
    "cos global-settings",
    "cos map-8021p",
    "cos map-dscp",
    "cos traffic-priority",
    "crypto acceleration-strategy",
    "crypto ca-bundle-manager",
    "crypto cert",
    "crypto cert-order-manager",
    "crypto client",
    "crypto crl",
    "crypto csr",
    "crypto key",
    "crypto master-key",
    "crypto server",
    "daemon-log-settings clusterd",
    "daemon-log-settings csyncd",
    "daemon-log-settings icr-eventd",
    "daemon-log-settings icrd",
    "daemon-log-settings lind",
    "daemon-log-settings mcpd",
    "daemon-log-settings tmm",
    "data-group external",
    "data-group internal",
    "datasync background-tasks",
    "datasync global-profile",
    "datasync local-profile",
    "debug drop-redirect-stats",
    "debug matcher",
    "debug register",
    "device device-context",
    "device-id attribute",
    "diags ihealth",
    "dns nameserver",
    "dns tsig-key",
    "dns zone",
    "dos autodos-file-object",
    "dos behavioral-signature",
    "dos bot-signature",
    "dos bot-signature-category",
    "dos device-config",
    "dos dns-nxdomain-stat",
    "dos dos-signature",
    "dos dynamic-signatures",
    "dos ip-uncommon-protolist",
    "dos ipv6-ext-hdr",
    "dos l4bdos-file-object",
    "dos network-whitelist",
    "dos profile",
    "dos profile-signatures",
    "dos stress-stats",
    "dos udp-portlist",
    "dos virtual",
    "dynad settings",
    "ecm cloud-provider",
    "ephemeral-auth ssh-security-config",
    "epsec epsec-package",
    "fdb tunnel",
    "fdb vlan",
    "file apache-ssl-cert",
    "file browser-capabilities-db",
    "file data-group",
    "file device-capabilities-db",
    "file external-monitor",
    "file ifile",
    "file lwtunneltbl",
    "file rewrite-rule",
    "file ssl-cert",
    "file ssl-crl",
    "file ssl-key",
    "firewall address-list",
    "firewall config-change-log",
    "firewall config-entity-id",
    "firewall global-fqdn-policy",
    "firewall global-rules",
    "firewall management-ip-rules",
    "firewall on-demand-compilation",
    "firewall on-demand-rule-deploy",
    "firewall policy",
    "firewall port-list",
    "firewall port-misuse-policy",
    "firewall rule-list",
    "firewall schedule",
    "firewall user-domain",
    "firewall user-list",
    "firewall uuid-default-autogenerate",
    "flowspec-route-injector profile",
    "fpga firmware-config",
    "global-settings analytics",
    "global-settings connection",
    "global-settings general",
    "global-settings gx",
    "global-settings hsl-flow",
    "global-settings hsl-report",
    "global-settings insert-content",
    "global-settings load-balancing",
    "global-settings metrics",
    "global-settings metrics-exclusions",
    "global-settings policy",
    "global-settings quota-mgmt",
    "global-settings rule",
    "global-settings session-mgmt-attributes",
    "global-settings subscriber-activity-log",
    "global-settings traffic-control",
    "html-rule comment-raise-event",
    "html-rule comment-remove",
    "html-rule tag-append-html",
    "html-rule tag-prepend-html",
    "html-rule tag-raise-event",
    "html-rule tag-remove",
    "html-rule tag-remove-attribute",
    "http profile",
    "icall istats-trigger",
    "icall script",
    "ip-intelligence blacklist-category",
    "ip-intelligence feed-list",
    "ip-intelligence global-policy",
    "ip-intelligence policy",
    "ipfix destination",
    "ipfix element",
    "ipfix irules",
    "ipsec ike-daemon",
    "ipsec ike-peer",
    "ipsec ipsec-policy",
    "ipsec manual-security-association",
    "ipsec traffic-selector",
    "log profile",
    "log-config filter",
    "log-config publisher",
    "monitor bigip",
    "monitor bigip-link",
    "monitor diameter",
    "monitor dns",
    "monitor external",
    "monitor firepass",
    "monitor ftp",
    "monitor gateway-icmp",
    "monitor gtp",
    "monitor http",
    "monitor https",
    "monitor icmp",
    "monitor imap",
    "monitor inband",
    "monitor ldap",
    "monitor module-score",
    "monitor mqtt",
    "monitor mssql",
    "monitor mysql",
    "monitor nntp",
    "monitor oracle",
    "monitor pop3",
    "monitor postgresql",
    "monitor radius",
    "monitor radius-accounting",
    "monitor real-server",
    "monitor rpc",
    "monitor sasp",
    "monitor scripted",
    "monitor sip",
    "monitor smb",
    "monitor smtp",
    "monitor snmp",
    "monitor snmp-dca",
    "monitor snmp-dca-base",
    "monitor snmp-link",
    "monitor soap",
    "monitor tcp",
    "monitor tcp-echo",
    "monitor tcp-half-open",
    "monitor udp",
    "monitor virtual-location",
    "monitor wap",
    "monitor wmi",
    "nat destination-translation",
    "nat policy",
    "nat source-translation",
    "ntlm machine-account",
    "ntlm ntlm-auth",
    "oauth db-instance",
    "oauth jwk-config",
    "oauth jwt-config",
    "oauth jwt-provider-list",
    "oauth oauth-claim",
    "oauth oauth-client-app",
    "oauth oauth-resource-server",
    "oauth oauth-scope",
    "packet-filter default-rules",
    "packet-filter policy",
    "persistence cookie",
    "persistence dest-addr",
    "persistence hash",
    "persistence mcp",
    "persistence msrdp",
    "persistence sip",
    "persistence source-addr",
    "persistence ssl",
    "persistence universal",
    "policy access-policy",
    "policy customization-group",
    "policy customization-languages",
    "policy customization-source",
    "policy image-file",
    "policy policy-item",
    "policy windows-group-policy-file",
    "pool a",
    "pool aaaa",
    "pool cname",
    "pool mx",
    "pool naptr",
    "pool srv",
    "profile access",
    "profile aimcp",
    "profile analytics",
    "profile apiprotection",
    "profile classification",
    "profile client-ssl",
    "profile connectivity",
    "profile diameter",
    "profile diameter-endpoint",
    "profile dns",
    "profile exchange",
    "profile fasthttp",
    "profile fastl4",
    "profile fix",
    "profile ftp",
    "profile html",
    "profile http",
    "profile http-compression",
    "profile http-proxy-connect",
    "profile http2",
    "profile ipother",
    "profile json",
    "profile mqtt",
    "profile oauth",
    "profile one-connect",
    "profile radius",
    "profile radius-aaa",
    "profile request-log",
    "profile rewrite",
    "profile server-ssl",
    "profile sip",
    "profile sse",
    "profile spm",
    "profile stream",
    "profile subscriber-mgmt",
    "profile tcp",
    "profile tcp-analytics",
    "profile udp",
    "profile vdi",
    "profile web-acceleration",
    "profile websocket",
    "protected zone",
    "protocol diameter-avp",
    "protocol radius-avp",
    "protocol-inspection common-config",
    "protocol-inspection compliance-map",
    "protocol-inspection compliance-objects",
    "protocol-inspection learning-stats",
    "protocol-inspection profile",
    "protocol-inspection signature",
    "quota-mgmt rating-group",
    "rate-shaping class",
    "rate-shaping color-policer",
    "rate-shaping drop-policy",
    "rate-shaping queue",
    "rate-shaping shaping-policy",
    "report custom-report-field",
    "report default-report",
    "reporting format-script",
    "resource address-space",
    "resource app-tunnel",
    "resource client-rate-class",
    "resource client-traffic-classifier",
    "resource ipv6-leasepool",
    "resource leasepool",
    "resource network-access",
    "resource portal-access",
    "resource sandbox",
    "resource webtop",
    "resource webtop-link",
    "routing access-list",
    "routing as-path",
    "routing bfd",
    "routing bgp",
    "routing community-list",
    "routing debug",
    "routing extcommunity-list",
    "routing prefix-list",
    "routing route-map",
    "saml artifact-resolution-service",
    "saml attribute-consuming-service",
    "saml auth-context-class-list",
    "scrubber profile",
    "sfc chain",
    "sfc sf",
    "sflow receiver",
    "shared-objects address-list",
    "shared-objects port-list",
    "software hotfix",
    "software image",
    "software signature",
    "software update",
    "software volume",
    "ssh ciphers",
    "ssh profile",
    "sso basic",
    "sso form-based",
    "sso form-basedv2",
    "sso kerberos",
    "sso ntlmv1",
    "sso ntlmv2",
    "sso oauth-bearer",
    "sso saml",
    "sso saml-resource",
    "sso saml-sp-automation",
    "sso saml-sp-connector",
    "tacdb customdb",
    "tacdb customdb-file",
    "tacdb licenseddb",
    "tunnels endpoint",
    "tunnels etherip",
    "tunnels fec",
    "tunnels geneve",
    "tunnels gre",
    "tunnels ipip",
    "tunnels ipsec",
    "tunnels lw4o6",
    "tunnels map",
    "tunnels ppp",
    "tunnels tcp-forward",
    "tunnels tunnel",
    "tunnels v6rd",
    "tunnels vxlan",
    "tunnels wccp",
    "turboflex profile-config",
    "url-db download-schedule",
    "url-db url-category",
    "wideip a",
    "wideip aaaa",
    "wideip cname",
    "wideip mx",
    "wideip naptr",
    "wideip srv",
];
const THREE_WORD_TYPES: &[&str] = &[
    "classification auto-update settings",
    "crypto cert-validation-response ocsp",
    "crypto cert-validator crl",
    "crypto cert-validator ocsp",
    "crypto fips external-hsm",
    "crypto fips key",
    "dns analytics global-settings",
    "dns cache global-settings",
    "dns cache resolver",
    "dns cache transparent",
    "dns cache validating-resolver",
    "dns dnssec key",
    "dns dnssec zone",
    "dns hpke key",
    "dns hpke profile",
    "icall handler periodic",
    "icall handler perpetual",
    "icall handler triggered",
    "log-config destination alertd",
    "log-config destination arcsight",
    "log-config destination ipfix",
    "log-config destination local-database",
    "log-config destination local-syslog",
    "log-config destination management-port",
    "log-config destination remote-high-speed-log",
    "log-config destination remote-syslog",
    "log-config destination splunk",
    "message-routing diameter peer",
    "message-routing diameter route",
    "message-routing diameter transport-config",
    "message-routing generic peer",
    "message-routing generic protocol",
    "message-routing generic route",
    "message-routing generic router",
    "message-routing generic transport-config",
    "message-routing mqtt peer",
    "message-routing mqtt route",
    "message-routing mqtt transport-config",
    "message-routing sip peer",
    "message-routing sip route",
    "message-routing sip transport-config",
    "policy agent aaa-active-directory",
    "policy agent aaa-client-cert",
    "policy agent aaa-crldp",
    "policy agent aaa-http",
    "policy agent aaa-ldap",
    "policy agent aaa-oauth",
    "policy agent aaa-ocsp",
    "policy agent aaa-radius",
    "policy agent aaa-saml",
    "policy agent aaa-securid",
    "policy agent acct-radius",
    "policy agent acct-tacacsplus",
    "policy agent api-authentication",
    "policy agent api-server-selection",
    "policy agent decision-box",
    "policy agent dynamic-acl",
    "policy agent ending-allow",
    "policy agent ending-deny",
    "policy agent ending-redirect",
    "policy agent endpoint-check-machine-cert",
    "policy agent endpoint-check-software",
    "policy agent endpoint-linux-check-file",
    "policy agent endpoint-linux-check-process",
    "policy agent endpoint-mac-check-file",
    "policy agent endpoint-mac-check-process",
    "policy agent endpoint-machine-info",
    "policy agent endpoint-windows-browser-cache-cleaner",
    "policy agent endpoint-windows-check-file",
    "policy agent endpoint-windows-check-process",
    "policy agent endpoint-windows-check-registry",
    "policy agent endpoint-windows-group-policy",
    "policy agent endpoint-windows-info-os",
    "policy agent endpoint-windows-protected-workspace",
    "policy agent external-logon-page",
    "policy agent http-header-modify",
    "policy agent ip-geolocation-lookup",
    "policy agent ip-reputation-lookup",
    "policy agent irule-event",
    "policy agent kerberos",
    "policy agent l7-protocol-lookup",
    "policy agent logging",
    "policy agent logon-page",
    "policy agent message-box",
    "policy agent oam",
    "policy agent oauth-authz",
    "policy agent request-classification",
    "policy agent resource-assign",
    "policy agent response-selection",
    "policy agent route-domain-selection",
    "policy agent server-cert-response-control",
    "policy agent server-cert-status",
    "policy agent session-check",
    "policy agent ssl-check",
    "policy agent tacacsplus",
    "policy agent variable-assign",
    "protocol profile gx",
    "protocol profile radius",
    "resource remote-desktop citrix",
    "resource remote-desktop citrix-client-bundle",
    "resource remote-desktop citrix-client-package-file",
    "resource remote-desktop quest",
    "resource remote-desktop rdp",
    "resource remote-desktop vmware-view",
    "routing profile bgp",
    "sflow global-settings http",
    "sflow global-settings interface",
    "sflow global-settings system",
    "sflow global-settings vlan",
];
const FOUR_WORD_TYPES: &[&str] = &[
    "dns cache records all",
    "dns cache records key",
    "dns cache records msg",
    "dns cache records nameserver",
    "dns cache records rrset",
    "message-routing diameter profile router",
    "message-routing diameter profile session",
    "message-routing mqtt profile router",
    "message-routing mqtt profile session",
    "message-routing sip profile router",
    "message-routing sip profile session",
];

const MINIMAL_ROUTES: &[RouteRow<&str>] = &[
    (
        ("analytics", "global-settings"),
        "analytics_global_settings",
    ),
    (
        ("api-protection", "profile apiprotection"),
        "api_protection_profile_apiprotection",
    ),
    (("api-protection", "response"), "api_protection_response"),
    (("api-protection", "server"), "api_protection_server"),
    (("apm", "aaa active-directory"), "apm_aaa_active_directory"),
    (
        ("apm", "aaa active-directory-trusted-domains"),
        "apm_aaa_active_directory_trusted_domains",
    ),
    (("apm", "aaa crldp"), "apm_aaa_crldp"),
    (
        ("apm", "aaa endpoint-management-system"),
        "apm_aaa_endpoint_management_system",
    ),
    (
        ("apm", "aaa f5-mfa-configuration"),
        "apm_aaa_f5_mfa_configuration",
    ),
    (
        ("apm", "aaa f5-service-connector"),
        "apm_aaa_f5_service_connector",
    ),
    (("apm", "aaa http"), "apm_aaa_http"),
    (
        ("apm", "aaa http-connector-request"),
        "apm_aaa_http_connector_request",
    ),
    (
        ("apm", "aaa http-connector-transport"),
        "apm_aaa_http_connector_transport",
    ),
    (("apm", "aaa kerberos"), "apm_aaa_kerberos"),
    (
        ("apm", "aaa kerberos-keytab-file"),
        "apm_aaa_kerberos_keytab_file",
    ),
    (("apm", "aaa ldap"), "apm_aaa_ldap"),
    (("apm", "aaa localdb"), "apm_aaa_localdb"),
    (("apm", "aaa oam"), "apm_aaa_oam"),
    (("apm", "aaa oauth-provider"), "apm_aaa_oauth_provider"),
    (("apm", "aaa oauth-request"), "apm_aaa_oauth_request"),
    (("apm", "aaa oauth-server"), "apm_aaa_oauth_server"),
    (("apm", "aaa ocsp"), "apm_aaa_ocsp"),
    (("apm", "aaa okta-connector"), "apm_aaa_okta_connector"),
    (("apm", "aaa radius"), "apm_aaa_radius"),
    (("apm", "aaa saml"), "apm_aaa_saml"),
    (
        ("apm", "aaa saml-idp-automation"),
        "apm_aaa_saml_idp_automation",
    ),
    (
        ("apm", "aaa saml-idp-connector"),
        "apm_aaa_saml_idp_connector",
    ),
    (("apm", "aaa securid"), "apm_aaa_securid"),
    (("apm", "aaa tacacsplus"), "apm_aaa_tacacsplus"),
    (("apm", "acl"), "apm_acl"),
    (("apm", "apm-avr-config"), "apm_apm_avr_config"),
    (("apm", "client image"), "apm_client_image"),
    (("apm", "client-packaging"), "apm_client_packaging"),
    (
        ("apm", "configuration captcha"),
        "apm_configuration_captcha",
    ),
    (("apm", "epsec epsec-package"), "apm_epsec_epsec_package"),
    (("apm", "log-setting"), "apm_log_setting"),
    (("apm", "ntlm machine-account"), "apm_ntlm_machine_account"),
    (("apm", "ntlm ntlm-auth"), "apm_ntlm_ntlm_auth"),
    (("apm", "oauth jwk-config"), "apm_oauth_jwk_config"),
    (("apm", "oauth jwt-config"), "apm_oauth_jwt_config"),
    (
        ("apm", "oauth jwt-provider-list"),
        "apm_oauth_jwt_provider_list",
    ),
    (("apm", "oauth oauth-claim"), "apm_oauth_oauth_claim"),
    (
        ("apm", "oauth oauth-client-app"),
        "apm_oauth_oauth_client_app",
    ),
    (
        ("apm", "oauth oauth-resource-server"),
        "apm_oauth_oauth_resource_server",
    ),
    (("apm", "oauth oauth-scope"), "apm_oauth_oauth_scope"),
    (
        ("apm", "policy customization-group"),
        "apm_policy_customization_group",
    ),
    (
        ("apm", "policy customization-languages"),
        "apm_policy_customization_languages",
    ),
    (("apm", "policy image-file"), "apm_policy_image_file"),
    (
        ("apm", "policy windows-group-policy-file"),
        "apm_policy_windows_group_policy_file",
    ),
    (("apm", "profile access"), "apm_profile_access"),
    (("apm", "profile connectivity"), "apm_profile_connectivity"),
    (("apm", "profile exchange"), "apm_profile_exchange"),
    (("apm", "profile oauth"), "apm_profile_oauth"),
    (("apm", "profile vdi"), "apm_profile_vdi"),
    (
        ("apm", "report custom-report-field"),
        "apm_report_custom_report_field",
    ),
    (
        ("apm", "resource address-space"),
        "apm_resource_address_space",
    ),
    (("apm", "resource app-tunnel"), "apm_resource_app_tunnel"),
    (
        ("apm", "resource client-rate-class"),
        "apm_resource_client_rate_class",
    ),
    (
        ("apm", "resource client-traffic-classifier"),
        "apm_resource_client_traffic_classifier",
    ),
    (
        ("apm", "resource ipv6-leasepool"),
        "apm_resource_ipv6_leasepool",
    ),
    (("apm", "resource leasepool"), "apm_resource_leasepool"),
    (
        ("apm", "resource network-access"),
        "apm_resource_network_access",
    ),
    (
        ("apm", "resource portal-access"),
        "apm_resource_portal_access",
    ),
    (
        ("apm", "resource remote-desktop citrix"),
        "apm_resource_remote_desktop_citrix",
    ),
    (
        ("apm", "resource remote-desktop citrix-client-bundle"),
        "apm_resource_remote_desktop_citrix_client_bundle",
    ),
    (
        ("apm", "resource remote-desktop citrix-client-package-file"),
        "apm_resource_remote_desktop_citrix_client_package_file",
    ),
    (
        ("apm", "resource remote-desktop quest"),
        "apm_resource_remote_desktop_quest",
    ),
    (
        ("apm", "resource remote-desktop rdp"),
        "apm_resource_remote_desktop_rdp",
    ),
    (
        ("apm", "resource remote-desktop vmware-view"),
        "apm_resource_remote_desktop_vmware_view",
    ),
    (("apm", "resource sandbox"), "apm_resource_sandbox"),
    (("apm", "resource webtop"), "apm_resource_webtop"),
    (("apm", "resource webtop-link"), "apm_resource_webtop_link"),
    (
        ("apm", "saml artifact-resolution-service"),
        "apm_saml_artifact_resolution_service",
    ),
    (
        ("apm", "saml attribute-consuming-service"),
        "apm_saml_attribute_consuming_service",
    ),
    (
        ("apm", "saml auth-context-class-list"),
        "apm_saml_auth_context_class_list",
    ),
    (("apm", "sso basic"), "apm_sso_basic"),
    (("apm", "sso form-based"), "apm_sso_form_based"),
    (("apm", "sso form-basedv2"), "apm_sso_form_basedv2"),
    (("apm", "sso kerberos"), "apm_sso_kerberos"),
    (("apm", "sso ntlmv1"), "apm_sso_ntlmv1"),
    (("apm", "sso ntlmv2"), "apm_sso_ntlmv2"),
    (("apm", "sso oauth-bearer"), "apm_sso_oauth_bearer"),
    (("apm", "sso saml"), "apm_sso_saml"),
    (("apm", "sso saml-resource"), "apm_sso_saml_resource"),
    (
        ("apm", "sso saml-sp-automation"),
        "apm_sso_saml_sp_automation",
    ),
    (
        ("apm", "sso saml-sp-connector"),
        "apm_sso_saml_sp_connector",
    ),
    (("apm", "swg-scheme"), "apm_swg_scheme"),
    (("apm", "url-filter"), "apm_url_filter"),
    (("asm", "policy"), "asm_policies"),
    (("cli", "admin-partitions"), "cli_admin_partitions"),
    (("cli", "alias private"), "cli_alias_private"),
    (("cli", "alias shared"), "cli_alias_shared"),
    (("cli", "global-settings"), "cli_global_settings"),
    (("cli", "preference"), "cli_preference"),
    (("cli", "script"), "cli_script"),
    (("cli", "transaction"), "cli_transaction"),
    (("cli", "version"), "cli_version"),
    (("cm", "config-sync"), "cm_config_sync"),
    (("ilx", "global-settings"), "ilx_global_settings"),
    (("ltm", "alg-log-profile"), "ltm_alg_log_profiles"),
    (
        ("ltm", "classification application"),
        "ltm_classification_application",
    ),
    (
        ("ltm", "classification auto-update settings"),
        "ltm_classification_auto_update_settings",
    ),
    (
        ("ltm", "classification category"),
        "ltm_classification_category",
    ),
    (("ltm", "classification ce"), "ltm_classification_ce"),
    (
        ("ltm", "classification signature-update-schedule"),
        "ltm_classification_signature_update_schedule",
    ),
    (
        ("ltm", "classification url-cat-policy"),
        "ltm_classification_url_cat_policy",
    ),
    (
        ("ltm", "classification url-category"),
        "ltm_classification_url_category",
    ),
    (
        ("ltm", "classification urldb-feed-list"),
        "ltm_classification_urldb_feed_list",
    ),
    (
        ("ltm", "classification urldb-file"),
        "ltm_classification_urldb_file",
    ),
    (
        ("ltm", "clientssl ocsp-stapling-responses"),
        "ltm_clientssl_ocsp_stapling_responses",
    ),
    (
        ("ltm", "clientssl-proxy cached-certs"),
        "ltm_clientssl_proxy_cached_certs",
    ),
    (("ltm", "default-node-monitor"), "ltm_default_node_monitor"),
    (
        ("ltm", "global-settings connection"),
        "ltm_global_settings_connection",
    ),
    (
        ("ltm", "global-settings general"),
        "ltm_global_settings_general",
    ),
    (("ltm", "global-settings rule"), "ltm_global_settings_rule"),
    (
        ("ltm", "global-settings traffic-control"),
        "ltm_global_settings_traffic_control",
    ),
    (
        ("ltm", "html-rule comment-raise-event"),
        "ltm_html_rule_comment_raise_event",
    ),
    (
        ("ltm", "html-rule comment-remove"),
        "ltm_html_rule_comment_remove",
    ),
    (
        ("ltm", "html-rule tag-append-html"),
        "ltm_html_rule_tag_append_html",
    ),
    (
        ("ltm", "html-rule tag-prepend-html"),
        "ltm_html_rule_tag_prepend_html",
    ),
    (
        ("ltm", "html-rule tag-raise-event"),
        "ltm_html_rule_tag_raise_event",
    ),
    (("ltm", "html-rule tag-remove"), "ltm_html_rule_tag_remove"),
    (
        ("ltm", "html-rule tag-remove-attribute"),
        "ltm_html_rule_tag_remove_attribute",
    ),
    (("ltm", "lsn-log-profile"), "ltm_lsn_log_profiles"),
    (("ltm", "lsn-pool"), "ltm_lsn_pools"),
    (("ltm", "rule-profiler"), "ltm_rule_profiler"),
    (("ltm", "tacdb customdb"), "ltm_tacdb_customdb"),
    (("ltm", "tacdb customdb-file"), "ltm_tacdb_customdb_file"),
    (("ltm", "tacdb licenseddb"), "ltm_tacdb_licenseddb"),
    (("net", "address-list"), "net_address_lists"),
    (("net", "arp"), "net_arp"),
    (("net", "bwc policy"), "net_bwc_policies"),
    (("net", "bwc priority-group"), "net_bwc_priority_groups"),
    (("net", "bwc traffic-group"), "net_bwc_traffic_groups"),
    (("net", "cos global-settings"), "net_cos_global_settings"),
    (("net", "cos map-8021p"), "net_cos_map_8021p"),
    (("net", "cos map-dscp"), "net_cos_map_dscp"),
    (("net", "cos traffic-priority"), "net_cos_traffic_priority"),
    (("net", "dag-globals"), "net_dag_globals"),
    (("net", "fdb tunnel"), "net_fdb_tunnel"),
    (("net", "fdb vlan"), "net_fdb_vlan"),
    (("net", "interface-cos"), "net_interface_cos"),
    (("net", "ipsec ike-daemon"), "net_ipsec_ike_daemon"),
    (("net", "ipsec ike-peer"), "net_ipsec_ike_peers"),
    (("net", "ipsec ipsec-policy"), "net_ipsec_ipsec_policies"),
    (
        ("net", "ipsec manual-security-association"),
        "net_ipsec_manual_security_associations",
    ),
    (
        ("net", "ipsec traffic-selector"),
        "net_ipsec_traffic_selectors",
    ),
    (
        ("net", "ipv6-subscriber-prefix-length"),
        "net_ipv6_subscriber_prefix_length",
    ),
    (("net", "lacp-globals"), "net_lacp_globals"),
    (("net", "lldp-globals"), "net_lldp_globals"),
    (("net", "multicast-globals"), "net_multicast_globals"),
    (("net", "ndp"), "net_ndp"),
    (("net", "packet-filter"), "net_packet_filter"),
    (
        ("net", "packet-filter-trusted"),
        "net_packet_filter_trusted",
    ),
    (("net", "port-mirror"), "net_port_mirror"),
    (("net", "rate-shaping class"), "net_rate_shaping_class"),
    (
        ("net", "rate-shaping color-policer"),
        "net_rate_shaping_color_policer",
    ),
    (
        ("net", "rate-shaping drop-policy"),
        "net_rate_shaping_drop_policy",
    ),
    (("net", "rate-shaping queue"), "net_rate_shaping_queue"),
    (
        ("net", "rate-shaping shaping-policy"),
        "net_rate_shaping_shaping_policy",
    ),
    (("net", "router-advertisement"), "net_router_advertisements"),
    (("net", "routing access-list"), "net_routing_access_lists"),
    (("net", "routing as-path"), "net_routing_as_paths"),
    (("net", "routing bfd"), "net_routing_bfd"),
    (("net", "routing bgp"), "net_routing_bgp"),
    (
        ("net", "routing community-list"),
        "net_routing_community_lists",
    ),
    (("net", "routing debug"), "net_routing_debug"),
    (
        ("net", "routing extcommunity-list"),
        "net_routing_extcommunity_lists",
    ),
    (("net", "routing prefix-list"), "net_routing_prefix_lists"),
    (("net", "routing profile bgp"), "net_routing_profile_bgp"),
    (("net", "routing route-map"), "net_routing_route_maps"),
    (("net", "rst-cause"), "net_rst_cause"),
    (("net", "self-allow"), "net_self_allow"),
    (("net", "service-policy"), "net_service_policy"),
    (("net", "sfc chain"), "net_sfc_chain"),
    (("net", "sfc sf"), "net_sfc_sf"),
    (("net", "stp-globals"), "net_stp_globals"),
    (("net", "timer-policy"), "net_timer_policy"),
    (("net", "trunk"), "net_trunk"),
    (("net", "tunnels endpoint"), "net_tunnels_endpoints"),
    (("net", "tunnels etherip"), "net_tunnels_etherip"),
    (("net", "tunnels fec"), "net_tunnels_fec"),
    (("net", "tunnels geneve"), "net_tunnels_geneve"),
    (("net", "tunnels gre"), "net_tunnels_gre"),
    (("net", "tunnels ipip"), "net_tunnels_ipip"),
    (("net", "tunnels ipsec"), "net_tunnels_ipsec"),
    (("net", "tunnels lw4o6"), "net_tunnels_lw4o6"),
    (("net", "tunnels map"), "net_tunnels_map"),
    (("net", "tunnels ppp"), "net_tunnels_ppp"),
    (("net", "tunnels tcp-forward"), "net_tunnels_tcp_forward"),
    (("net", "tunnels v6rd"), "net_tunnels_v6rd"),
    (("net", "tunnels vxlan"), "net_tunnels_vxlan"),
    (("net", "tunnels wccp"), "net_tunnels_wccp"),
    (("net", "vlan-group"), "net_vlan_group"),
    (("net", "wccp"), "net_wccp"),
    (("pem", "global-settings analytics"), "pem_gs_analytics"),
    (("pem", "global-settings gx"), "pem_gs_gx"),
    (("pem", "global-settings hsl-flow"), "pem_gs_hsl_flow"),
    (("pem", "global-settings hsl-report"), "pem_gs_hsl_report"),
    (
        ("pem", "global-settings insert-content"),
        "pem_gs_insert_content",
    ),
    (("pem", "global-settings policy"), "pem_gs_policy"),
    (("pem", "global-settings quota-mgmt"), "pem_gs_quota_mgmt"),
    (
        ("pem", "global-settings session-mgmt-attributes"),
        "pem_gs_session_mgmt_attributes",
    ),
    (
        ("pem", "global-settings subscriber-activity-log"),
        "pem_gs_subscriber_activity_log",
    ),
    (
        ("pem", "protocol diameter-avp"),
        "pem_protocol_diameter_avp",
    ),
    (("pem", "protocol profile gx"), "pem_protocol_profile_gx"),
    (
        ("pem", "protocol profile radius"),
        "pem_protocol_profile_radius",
    ),
    (("pem", "protocol radius-avp"), "pem_protocol_radius_avp"),
    (
        ("pem", "reporting format-script"),
        "pem_reporting_format_script",
    ),
    (("pem", "subscriber"), "pem_subscriber"),
    (("pem", "subscriber-attribute"), "pem_subscriber_attribute"),
    (
        ("security", "analytics settings"),
        "security_analytics_settings",
    ),
    (
        ("security", "anti-fraud profile"),
        "security_anti_fraud_profiles",
    ),
    (
        ("security", "anti-fraud signatures-update"),
        "security_anti_fraud_signatures_update",
    ),
    (
        ("security", "blacklist-publisher category"),
        "security_blacklist_publisher_categories",
    ),
    (
        ("security", "blacklist-publisher profile"),
        "security_blacklist_publisher_profiles",
    ),
    (
        ("security", "bot-defense signature"),
        "security_bot_defense_signatures",
    ),
    (
        ("security", "bot-defense signature-category"),
        "security_bot_defense_signature_categories",
    ),
    (
        ("security", "cloud-services connector"),
        "security_cloud_services_connectors",
    ),
    (
        ("security", "datasync background-tasks"),
        "security_datasync_background_tasks",
    ),
    (
        ("security", "datasync global-profile"),
        "security_datasync_global_profiles",
    ),
    (
        ("security", "datasync local-profile"),
        "security_datasync_local_profiles",
    ),
    (
        ("security", "debug drop-redirect-stats"),
        "security_debug_drop_redirect_stats",
    ),
    (("security", "debug matcher"), "security_debug_matcher"),
    (("security", "debug register"), "security_debug_register"),
    (
        ("security", "device device-context"),
        "security_device_device_context",
    ),
    (
        ("security", "dos autodos-file-object"),
        "security_dos_autodos_file_objects",
    ),
    (
        ("security", "dos behavioral-signature"),
        "security_dos_behavioral_signatures",
    ),
    (
        ("security", "dos bot-signature"),
        "security_dos_bot_signatures",
    ),
    (
        ("security", "dos bot-signature-category"),
        "security_dos_bot_signature_categories",
    ),
    (
        ("security", "dos device-config"),
        "security_dos_device_config",
    ),
    (
        ("security", "dos dns-nxdomain-stat"),
        "security_dos_dns_nxdomain_stat",
    ),
    (
        ("security", "dos dos-signature"),
        "security_dos_dos_signatures",
    ),
    (
        ("security", "dos dynamic-signatures"),
        "security_dos_dynamic_signatures",
    ),
    (
        ("security", "dos ip-uncommon-protolist"),
        "security_dos_ip_uncommon_protolists",
    ),
    (
        ("security", "dos ipv6-ext-hdr"),
        "security_dos_ipv6_ext_hdr",
    ),
    (
        ("security", "dos l4bdos-file-object"),
        "security_dos_l4bdos_file_objects",
    ),
    (
        ("security", "dos network-whitelist"),
        "security_dos_network_whitelists",
    ),
    (
        ("security", "dos profile-signatures"),
        "security_dos_profile_signatures",
    ),
    (
        ("security", "dos stress-stats"),
        "security_dos_stress_stats",
    ),
    (
        ("security", "dos udp-portlist"),
        "security_dos_udp_portlists",
    ),
    (("security", "dos virtual"), "security_dos_virtuals"),
    (
        ("security", "flowspec-route-injector profile"),
        "security_flowspec_route_injector_profiles",
    ),
    (
        ("security", "ip-intelligence blacklist-category"),
        "security_ip_intelligence_blacklist_categories",
    ),
    (
        ("security", "protocol-inspection common-config"),
        "security_protocol_inspection_common_config",
    ),
    (
        ("security", "protocol-inspection learning-stats"),
        "security_protocol_inspection_learning_stats",
    ),
    (
        ("security", "protocol-inspection profile"),
        "security_protocol_inspection_profiles",
    ),
    (
        ("security", "protocol-inspection signature"),
        "security_protocol_inspection_signatures",
    ),
    (
        ("security", "scrubber profile"),
        "security_scrubber_profiles",
    ),
    (
        ("security", "shared-objects address-list"),
        "security_shared_objects_address_lists",
    ),
    (
        ("security", "shared-objects port-list"),
        "security_shared_objects_port_lists",
    ),
    (("security", "ssh ciphers"), "security_ssh_ciphers"),
    (("sys", "alert lcd"), "sys_alert_lcd"),
    (("sys", "aom"), "sys_aom"),
    (("sys", "appiq config"), "sys_appiq_config"),
    (
        ("sys", "application apl-script"),
        "sys_application_apl_script",
    ),
    (
        ("sys", "application custom-stat"),
        "sys_application_custom_stat",
    ),
    (("sys", "application service"), "sys_application_service"),
    (("sys", "application template"), "sys_application_template"),
    (("sys", "autoscale-group"), "sys_autoscale_group"),
    (("sys", "cluster"), "sys_cluster"),
    (("sys", "compatibility-level"), "sys_compatibility_level"),
    (("sys", "config"), "sys_config"),
    (("sys", "console"), "sys_console"),
    (
        ("sys", "crypto acceleration-strategy"),
        "sys_crypto_acceleration_strategy",
    ),
    (
        ("sys", "crypto ca-bundle-manager"),
        "sys_crypto_ca_bundle_manager",
    ),
    (("sys", "crypto cert"), "sys_crypto_cert"),
    (
        ("sys", "crypto cert-order-manager"),
        "sys_crypto_cert_order_manager",
    ),
    (
        ("sys", "crypto cert-validation-response ocsp"),
        "sys_crypto_cert_validation_response_ocsp",
    ),
    (
        ("sys", "crypto cert-validator crl"),
        "sys_crypto_cert_validator_crl",
    ),
    (
        ("sys", "crypto cert-validator ocsp"),
        "sys_crypto_cert_validator_ocsp",
    ),
    (("sys", "crypto client"), "sys_crypto_client"),
    (("sys", "crypto crl"), "sys_crypto_crl"),
    (("sys", "crypto csr"), "sys_crypto_csr"),
    (
        ("sys", "crypto fips external-hsm"),
        "sys_crypto_fips_external_hsm",
    ),
    (("sys", "crypto fips key"), "sys_crypto_fips_key"),
    (("sys", "crypto key"), "sys_crypto_key"),
    (("sys", "crypto master-key"), "sys_crypto_master_key"),
    (("sys", "crypto server"), "sys_crypto_server"),
    (
        ("sys", "daemon-log-settings clusterd"),
        "sys_daemon_log_settings_clusterd",
    ),
    (
        ("sys", "daemon-log-settings csyncd"),
        "sys_daemon_log_settings_csyncd",
    ),
    (
        ("sys", "daemon-log-settings icr-eventd"),
        "sys_daemon_log_settings_icr_eventd",
    ),
    (
        ("sys", "daemon-log-settings icrd"),
        "sys_daemon_log_settings_icrd",
    ),
    (
        ("sys", "daemon-log-settings lind"),
        "sys_daemon_log_settings_lind",
    ),
    (
        ("sys", "daemon-log-settings mcpd"),
        "sys_daemon_log_settings_mcpd",
    ),
    (
        ("sys", "daemon-log-settings tmm"),
        "sys_daemon_log_settings_tmm",
    ),
    (("sys", "datastor"), "sys_datastor"),
    (("sys", "db"), "sys_db"),
    (("sys", "default-config"), "sys_default_config"),
    (("sys", "diags ihealth"), "sys_diags_ihealth"),
    (("sys", "dynad settings"), "sys_dynad_settings"),
    (("sys", "ecm cloud-provider"), "sys_ecm_cloud_provider"),
    (("sys", "failover"), "sys_failover"),
    (("sys", "feature-module"), "sys_feature_module"),
    (("sys", "file apache-ssl-cert"), "sys_file_apache_ssl_cert"),
    (
        ("sys", "file browser-capabilities-db"),
        "sys_file_browser_capabilities_db",
    ),
    (("sys", "file data-group"), "sys_file_data_group"),
    (
        ("sys", "file device-capabilities-db"),
        "sys_file_device_capabilities_db",
    ),
    (
        ("sys", "file external-monitor"),
        "sys_file_external_monitor",
    ),
    (("sys", "file ifile"), "sys_file_ifile"),
    (("sys", "file lwtunneltbl"), "sys_file_lwtunneltbl"),
    (("sys", "file rewrite-rule"), "sys_file_rewrite_rule"),
    (("sys", "file ssl-crl"), "sys_file_ssl_crl"),
    (("sys", "fpga firmware-config"), "sys_fpga_firmware_config"),
    (("sys", "ha-group"), "sys_ha_group"),
    (("sys", "httpd"), "sys_httpd"),
    (
        ("sys", "icall handler periodic"),
        "sys_icall_handler_periodic",
    ),
    (
        ("sys", "icall handler perpetual"),
        "sys_icall_handler_perpetual",
    ),
    (
        ("sys", "icall handler triggered"),
        "sys_icall_handler_triggered",
    ),
    (("sys", "icall istats-trigger"), "sys_icall_istats_trigger"),
    (("sys", "icall script"), "sys_icall_script"),
    (("sys", "internal-proxy"), "sys_internal_proxy"),
    (("sys", "ipfix destination"), "sys_ipfix_destination"),
    (("sys", "ipfix element"), "sys_ipfix_element"),
    (("sys", "ipfix irules"), "sys_ipfix_irules"),
    (
        ("sys", "log-config destination alertd"),
        "sys_log_config_destination_alertd",
    ),
    (
        ("sys", "log-config destination arcsight"),
        "sys_log_config_destination_arcsight",
    ),
    (
        ("sys", "log-config destination ipfix"),
        "sys_log_config_destination_ipfix",
    ),
    (
        ("sys", "log-config destination local-database"),
        "sys_log_config_destination_local_database",
    ),
    (
        ("sys", "log-config destination local-syslog"),
        "sys_log_config_destination_local_syslog",
    ),
    (
        ("sys", "log-config destination management-port"),
        "sys_log_config_destination_management_port",
    ),
    (
        ("sys", "log-config destination remote-high-speed-log"),
        "sys_log_config_destination_remote_high_speed_log",
    ),
    (
        ("sys", "log-config destination remote-syslog"),
        "sys_log_config_destination_remote_syslog",
    ),
    (
        ("sys", "log-config destination splunk"),
        "sys_log_config_destination_splunk",
    ),
    (("sys", "log-config filter"), "sys_log_config_filter"),
    (("sys", "log-config publisher"), "sys_log_config_publisher"),
    (("sys", "log-rotate"), "sys_log_rotate"),
    (("sys", "management-dhcp"), "sys_management_dhcp"),
    (("sys", "management-ip"), "sys_management_ip"),
    (("sys", "management-ovsdb"), "sys_management_ovsdb"),
    (
        ("sys", "management-proxy-config"),
        "sys_management_proxy_config",
    ),
    (("sys", "outbound-smtp"), "sys_outbound_smtp"),
    (
        ("sys", "sflow global-settings http"),
        "sys_sflow_global_settings_http",
    ),
    (
        ("sys", "sflow global-settings interface"),
        "sys_sflow_global_settings_interface",
    ),
    (
        ("sys", "sflow global-settings system"),
        "sys_sflow_global_settings_system",
    ),
    (
        ("sys", "sflow global-settings vlan"),
        "sys_sflow_global_settings_vlan",
    ),
    (("sys", "sflow receiver"), "sys_sflow_receiver"),
    (("sys", "smtp-server"), "sys_smtp_server"),
    (("sys", "software hotfix"), "sys_software_hotfix"),
    (("sys", "software image"), "sys_software_image"),
    (("sys", "software signature"), "sys_software_signature"),
    (("sys", "software update"), "sys_software_update"),
    (("sys", "software volume"), "sys_software_volume"),
    (("sys", "sshd"), "sys_sshd"),
    (("sys", "state-mirroring"), "sys_state_mirroring"),
    (("sys", "syslog"), "sys_syslog"),
    (("sys", "tmm-traffic"), "sys_tmm_traffic"),
    (("sys", "traffic"), "sys_traffic"),
    (
        ("sys", "turboflex profile-config"),
        "sys_turboflex_profile_config",
    ),
    (("sys", "ucs"), "sys_ucs"),
    (
        ("sys", "url-db download-schedule"),
        "sys_url_db_download_schedule",
    ),
    (("sys", "url-db url-category"), "sys_url_db_url_category"),
    (("vcmp", "guest"), "vcmp_guests"),
    (("vcmp", "traffic-profile"), "vcmp_traffic_profiles"),
    (("vcmp", "virtual-disk"), "vcmp_virtual_disks"),
    (
        ("vcmp", "virtual-disk-template"),
        "vcmp_virtual_disk_templates",
    ),
    (("wom", "endpoint-discovery"), "wom_endpoint_discovery"),
];

/// Typed `named` dispatch routes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NamedRoute {
    /// Place in `apm_ephemeral_auth_ssh_security_configs`.
    ApmEphemeralAuthSshSecurityConfigs,
    /// Place in `apm_oauth_db_instances`.
    ApmOauthDbInstances,
    /// Place in `apm_policy_access_policies`.
    ApmPolicyAccessPolicies,
    /// Place in `apm_policy_customization_sources`.
    ApmPolicyCustomizationSources,
    /// Place in `apm_policy_items`.
    ApmPolicyItems,
    /// Place in `auth_apm_auths`.
    AuthApmAuths,
    /// Place in `auth_cert_ldaps`.
    AuthCertLdaps,
    /// Place in `auth_ldaps`.
    AuthLdaps,
    /// Place in `auth_partitions`.
    AuthPartitions,
    /// Place in `auth_radius`.
    AuthRadius,
    /// Place in `auth_radius_servers`.
    AuthRadiusServers,
    /// Place in `auth_tacacs`.
    AuthTacacs,
    /// Place in `auth_users`.
    AuthUsers,
    /// Place in `cm_certs`.
    CmCerts,
    /// Place in `cm_devices`.
    CmDevices,
    /// Place in `cm_device_groups`.
    CmDeviceGroups,
    /// Place in `cm_ha_groups`.
    CmHaGroups,
    /// Place in `cm_keys`.
    CmKeys,
    /// Place in `cm_traffic_groups`.
    CmTrafficGroups,
    /// Place in `cm_trust_domains`.
    CmTrustDomains,
    /// Place in `gtm_datacenters`.
    GtmDatacenters,
    /// Place in `gtm_distributed_apps`.
    GtmDistributedApps,
    /// Place in `gtm_links`.
    GtmLinks,
    /// Place in `gtm_listeners`.
    GtmListeners,
    /// Place in `gtm_listener_doh_proxies`.
    GtmListenerDohProxies,
    /// Place in `gtm_listener_doh_servers`.
    GtmListenerDohServers,
    /// Place in `gtm_prober_pools`.
    GtmProberPools,
    /// Place in `gtm_regions`.
    GtmRegions,
    /// Place in `gtm_rules`.
    GtmRules,
    /// Place in `gtm_servers`.
    GtmServers,
    /// Place in `ltm_cipher_groups`.
    LtmCipherGroups,
    /// Place in `ltm_cipher_rules`.
    LtmCipherRules,
    /// Place in `ltm_dns_cache_resolvers`.
    LtmDnsCacheResolvers,
    /// Place in `ltm_dns_cache_transparent`.
    LtmDnsCacheTransparent,
    /// Place in `ltm_dns_cache_validating_resolvers`.
    LtmDnsCacheValidatingResolvers,
    /// Place in `ltm_dns_dnssec_keys`.
    LtmDnsDnssecKeys,
    /// Place in `ltm_dns_dnssec_zones`.
    LtmDnsDnssecZones,
    /// Place in `ltm_dns_hpke_keys`.
    LtmDnsHpkeKeys,
    /// Place in `ltm_dns_hpke_profiles`.
    LtmDnsHpkeProfiles,
    /// Place in `ltm_dns_nameservers`.
    LtmDnsNameservers,
    /// Place in `ltm_dns_tsig_keys`.
    LtmDnsTsigKeys,
    /// Place in `ltm_dns_zones`.
    LtmDnsZones,
    /// Place in `ltm_eviction_policies`.
    LtmEvictionPolicies,
    /// Place in `ltm_ifiles`.
    LtmIfiles,
    /// Place in `ltm_nats`.
    LtmNats,
    /// Place in `ltm_policy_strategies`.
    LtmPolicyStrategies,
    /// Place in `ltm_rate_classes`.
    LtmRateClasses,
    /// Place in `ltm_snats`.
    LtmSnats,
    /// Place in `ltm_snat_translations`.
    LtmSnatTranslations,
    /// Place in `ltm_traffic_classes`.
    LtmTrafficClasses,
    /// Place in `ltm_traffic_matching_criteria`.
    LtmTrafficMatchingCriteria,
    /// Place in `net_dns_resolvers`.
    NetDnsResolvers,
    /// Place in `net_interfaces`.
    NetInterfaces,
    /// Place in `net_port_lists`.
    NetPortLists,
    /// Place in `net_routes`.
    NetRoutes,
    /// Place in `net_route_domains`.
    NetRouteDomains,
    /// Place in `net_selves`.
    NetSelves,
    /// Place in `net_stps`.
    NetStps,
    /// Place in `net_tunnels`.
    NetTunnels,
    /// Place in `net_vlans`.
    NetVlans,
    /// Place in `pem_forwarding_endpoints`.
    PemForwardingEndpoints,
    /// Place in `pem_interception_endpoints`.
    PemInterceptionEndpoints,
    /// Place in `pem_rules`.
    PemRules,
    /// Place in `pem_listeners`.
    PemListeners,
    /// Place in `pem_policies`.
    PemPolicies,
    /// Place in `pem_rating_groups`.
    PemRatingGroups,
    /// Place in `pem_service_chain_endpoints`.
    PemServiceChainEndpoints,
    /// Place in `security_bot_defense_profiles`.
    SecurityBotDefenseProfiles,
    /// Place in `security_device_id_attributes`.
    SecurityDeviceIdAttributes,
    /// Place in `security_dos_profiles`.
    SecurityDosProfiles,
    /// Place in `security_firewall_address_lists`.
    SecurityFirewallAddressLists,
    /// Place in `security_firewall_config_entity_ids`.
    SecurityFirewallConfigEntityIds,
    /// Place in `security_firewall_policies`.
    SecurityFirewallPolicies,
    /// Place in `security_firewall_port_lists`.
    SecurityFirewallPortLists,
    /// Place in `security_firewall_port_misuse_policies`.
    SecurityFirewallPortMisusePolicies,
    /// Place in `security_firewall_rule_lists`.
    SecurityFirewallRuleLists,
    /// Place in `security_firewall_schedules`.
    SecurityFirewallSchedules,
    /// Place in `security_firewall_user_domains`.
    SecurityFirewallUserDomains,
    /// Place in `security_firewall_user_lists`.
    SecurityFirewallUserLists,
    /// Place in `security_http_profiles`.
    SecurityHttpProfiles,
    /// Place in `security_ip_intelligence_feed_lists`.
    SecurityIpIntelligenceFeedLists,
    /// Place in `security_ip_intelligence_policies`.
    SecurityIpIntelligencePolicies,
    /// Place in `security_log_profiles`.
    SecurityLogProfiles,
    /// Place in `security_nat_destination_translations`.
    SecurityNatDestinationTranslations,
    /// Place in `security_nat_policies`.
    SecurityNatPolicies,
    /// Place in `security_nat_source_translations`.
    SecurityNatSourceTranslations,
    /// Place in `security_packet_filter_policies`.
    SecurityPacketFilterPolicies,
    /// Place in `security_protected_zones`.
    SecurityProtectedZones,
    /// Place in `security_pi_compliance_maps`.
    SecurityPiComplianceMaps,
    /// Place in `security_pi_compliance_objects`.
    SecurityPiComplianceObjects,
    /// Place in `security_ssh_profiles`.
    SecuritySshProfiles,
    /// Place in `security_zones`.
    SecurityZones,
    /// Place in `sys_file_ssl_certs`.
    SysFileSslCerts,
    /// Place in `sys_file_ssl_keys`.
    SysFileSslKeys,
    /// Place in `sys_folders`.
    SysFolders,
    /// Place in `sys_management_routes`.
    SysManagementRoutes,
    /// Place in `sys_provisions`.
    SysProvisions,
}

const NAMED_ROUTES: &[RouteRow<NamedRoute>] = &[
    (
        ("apm", "ephemeral-auth ssh-security-config"),
        NamedRoute::ApmEphemeralAuthSshSecurityConfigs,
    ),
    (
        ("apm", "oauth db-instance"),
        NamedRoute::ApmOauthDbInstances,
    ),
    (
        ("apm", "policy access-policy"),
        NamedRoute::ApmPolicyAccessPolicies,
    ),
    (
        ("apm", "policy customization-source"),
        NamedRoute::ApmPolicyCustomizationSources,
    ),
    (("apm", "policy policy-item"), NamedRoute::ApmPolicyItems),
    (("auth", "apm-auth"), NamedRoute::AuthApmAuths),
    (("auth", "cert-ldap"), NamedRoute::AuthCertLdaps),
    (("auth", "ldap"), NamedRoute::AuthLdaps),
    (("auth", "partition"), NamedRoute::AuthPartitions),
    (("auth", "radius"), NamedRoute::AuthRadius),
    (("auth", "radius-server"), NamedRoute::AuthRadiusServers),
    (("auth", "tacacs"), NamedRoute::AuthTacacs),
    (("auth", "user"), NamedRoute::AuthUsers),
    (("cm", "cert"), NamedRoute::CmCerts),
    (("cm", "device"), NamedRoute::CmDevices),
    (("cm", "device-group"), NamedRoute::CmDeviceGroups),
    (("cm", "ha-group"), NamedRoute::CmHaGroups),
    (("cm", "key"), NamedRoute::CmKeys),
    (("cm", "traffic-group"), NamedRoute::CmTrafficGroups),
    (("cm", "trust-domain"), NamedRoute::CmTrustDomains),
    (("gtm", "datacenter"), NamedRoute::GtmDatacenters),
    (("gtm", "distributed-app"), NamedRoute::GtmDistributedApps),
    (("gtm", "link"), NamedRoute::GtmLinks),
    (("gtm", "listener"), NamedRoute::GtmListeners),
    (
        ("gtm", "listener-doh-proxy"),
        NamedRoute::GtmListenerDohProxies,
    ),
    (
        ("gtm", "listener-doh-server"),
        NamedRoute::GtmListenerDohServers,
    ),
    (("gtm", "prober-pool"), NamedRoute::GtmProberPools),
    (("gtm", "region"), NamedRoute::GtmRegions),
    (("gtm", "rule"), NamedRoute::GtmRules),
    (("gtm", "server"), NamedRoute::GtmServers),
    (("ltm", "cipher group"), NamedRoute::LtmCipherGroups),
    (("ltm", "cipher rule"), NamedRoute::LtmCipherRules),
    (
        ("ltm", "dns cache resolver"),
        NamedRoute::LtmDnsCacheResolvers,
    ),
    (
        ("ltm", "dns cache transparent"),
        NamedRoute::LtmDnsCacheTransparent,
    ),
    (
        ("ltm", "dns cache validating-resolver"),
        NamedRoute::LtmDnsCacheValidatingResolvers,
    ),
    (("ltm", "dns dnssec key"), NamedRoute::LtmDnsDnssecKeys),
    (("ltm", "dns dnssec zone"), NamedRoute::LtmDnsDnssecZones),
    (("ltm", "dns hpke key"), NamedRoute::LtmDnsHpkeKeys),
    (("ltm", "dns hpke profile"), NamedRoute::LtmDnsHpkeProfiles),
    (("ltm", "dns nameserver"), NamedRoute::LtmDnsNameservers),
    (("ltm", "dns tsig-key"), NamedRoute::LtmDnsTsigKeys),
    (("ltm", "dns zone"), NamedRoute::LtmDnsZones),
    (("ltm", "eviction-policy"), NamedRoute::LtmEvictionPolicies),
    (("ltm", "ifile"), NamedRoute::LtmIfiles),
    (("ltm", "nat"), NamedRoute::LtmNats),
    (("ltm", "policy-strategy"), NamedRoute::LtmPolicyStrategies),
    (("ltm", "rate-class"), NamedRoute::LtmRateClasses),
    (("ltm", "snat"), NamedRoute::LtmSnats),
    (("ltm", "snat-translation"), NamedRoute::LtmSnatTranslations),
    (("ltm", "traffic-class"), NamedRoute::LtmTrafficClasses),
    (
        ("ltm", "traffic-matching-criteria"),
        NamedRoute::LtmTrafficMatchingCriteria,
    ),
    (("net", "dns-resolver"), NamedRoute::NetDnsResolvers),
    (("net", "interface"), NamedRoute::NetInterfaces),
    (("net", "port-list"), NamedRoute::NetPortLists),
    (("net", "route"), NamedRoute::NetRoutes),
    (("net", "route-domain"), NamedRoute::NetRouteDomains),
    (("net", "self"), NamedRoute::NetSelves),
    (("net", "stp"), NamedRoute::NetStps),
    (("net", "tunnels tunnel"), NamedRoute::NetTunnels),
    (("net", "vlan"), NamedRoute::NetVlans),
    (
        ("pem", "forwarding-endpoint"),
        NamedRoute::PemForwardingEndpoints,
    ),
    (
        ("pem", "interception-endpoint"),
        NamedRoute::PemInterceptionEndpoints,
    ),
    (("pem", "irule"), NamedRoute::PemRules),
    (("pem", "listener"), NamedRoute::PemListeners),
    (("pem", "policy"), NamedRoute::PemPolicies),
    (
        ("pem", "quota-mgmt rating-group"),
        NamedRoute::PemRatingGroups,
    ),
    (
        ("pem", "service-chain-endpoint"),
        NamedRoute::PemServiceChainEndpoints,
    ),
    (
        ("security", "bot-defense profile"),
        NamedRoute::SecurityBotDefenseProfiles,
    ),
    (
        ("security", "device-id attribute"),
        NamedRoute::SecurityDeviceIdAttributes,
    ),
    (("security", "dos profile"), NamedRoute::SecurityDosProfiles),
    (
        ("security", "firewall address-list"),
        NamedRoute::SecurityFirewallAddressLists,
    ),
    (
        ("security", "firewall config-entity-id"),
        NamedRoute::SecurityFirewallConfigEntityIds,
    ),
    (
        ("security", "firewall policy"),
        NamedRoute::SecurityFirewallPolicies,
    ),
    (
        ("security", "firewall port-list"),
        NamedRoute::SecurityFirewallPortLists,
    ),
    (
        ("security", "firewall port-misuse-policy"),
        NamedRoute::SecurityFirewallPortMisusePolicies,
    ),
    (
        ("security", "firewall rule-list"),
        NamedRoute::SecurityFirewallRuleLists,
    ),
    (
        ("security", "firewall schedule"),
        NamedRoute::SecurityFirewallSchedules,
    ),
    (
        ("security", "firewall user-domain"),
        NamedRoute::SecurityFirewallUserDomains,
    ),
    (
        ("security", "firewall user-list"),
        NamedRoute::SecurityFirewallUserLists,
    ),
    (
        ("security", "http profile"),
        NamedRoute::SecurityHttpProfiles,
    ),
    (
        ("security", "ip-intelligence feed-list"),
        NamedRoute::SecurityIpIntelligenceFeedLists,
    ),
    (
        ("security", "ip-intelligence policy"),
        NamedRoute::SecurityIpIntelligencePolicies,
    ),
    (("security", "log profile"), NamedRoute::SecurityLogProfiles),
    (
        ("security", "nat destination-translation"),
        NamedRoute::SecurityNatDestinationTranslations,
    ),
    (("security", "nat policy"), NamedRoute::SecurityNatPolicies),
    (
        ("security", "nat source-translation"),
        NamedRoute::SecurityNatSourceTranslations,
    ),
    (
        ("security", "packet-filter policy"),
        NamedRoute::SecurityPacketFilterPolicies,
    ),
    (
        ("security", "protected zone"),
        NamedRoute::SecurityProtectedZones,
    ),
    (
        ("security", "protocol-inspection compliance-map"),
        NamedRoute::SecurityPiComplianceMaps,
    ),
    (
        ("security", "protocol-inspection compliance-objects"),
        NamedRoute::SecurityPiComplianceObjects,
    ),
    (("security", "ssh profile"), NamedRoute::SecuritySshProfiles),
    (("security", "zone"), NamedRoute::SecurityZones),
    (("sys", "file ssl-cert"), NamedRoute::SysFileSslCerts),
    (("sys", "file ssl-key"), NamedRoute::SysFileSslKeys),
    (("sys", "folder"), NamedRoute::SysFolders),
    (("sys", "management-route"), NamedRoute::SysManagementRoutes),
    (("sys", "provision"), NamedRoute::SysProvisions),
];

/// Typed `singleton` dispatch routes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SingletonRoute {
    /// Place in `apm_report_default_report`.
    ApmReportDefaultReport,
    /// Place in `auth_login_failures`.
    AuthLoginFailures,
    /// Place in `auth_password`.
    AuthPassword,
    /// Place in `auth_password_policy`.
    AuthPasswordPolicy,
    /// Place in `auth_remote_role`.
    AuthRemoteRole,
    /// Place in `auth_remote_user`.
    AuthRemoteUser,
    /// Place in `auth_source`.
    AuthSource,
    /// Place in `gtm_global_settings_general`.
    GtmGlobalSettingsGeneral,
    /// Place in `gtm_global_settings_load_balancing`.
    GtmGlobalSettingsLoadBalancing,
    /// Place in `gtm_global_settings_metrics`.
    GtmGlobalSettingsMetrics,
    /// Place in `gtm_global_settings_metrics_exclusions`.
    GtmGlobalSettingsMetricsExclusions,
    /// Place in `ltm_dns_analytics_global_settings`.
    LtmDnsAnalyticsGlobalSettings,
    /// Place in `ltm_dns_cache_global_settings`.
    LtmDnsCacheGlobalSettings,
    /// Place in `security_firewall_config_change_log`.
    SecurityFirewallConfigChangeLog,
    /// Place in `security_firewall_global_fqdn_policy`.
    SecurityFirewallGlobalFqdnPolicy,
    /// Place in `security_firewall_global_rules`.
    SecurityFirewallGlobalRules,
    /// Place in `security_firewall_management_ip_rules`.
    SecurityFirewallManagementIpRules,
    /// Place in `security_firewall_on_demand_compilation`.
    SecurityFirewallOnDemandCompilation,
    /// Place in `security_firewall_on_demand_rule_deploy`.
    SecurityFirewallOnDemandRuleDeploy,
    /// Place in `security_firewall_uuid_default_autogenerate`.
    SecurityFirewallUuidDefaultAutogenerate,
    /// Place in `security_ip_intelligence_global_policy`.
    SecurityIpIntelligenceGlobalPolicy,
    /// Place in `security_packet_filter_default_rules`.
    SecurityPacketFilterDefaultRules,
    /// Place in `sys_dns`.
    SysDns,
    /// Place in `sys_global_settings`.
    SysGlobalSettings,
    /// Place in `sys_ntp`.
    SysNtp,
    /// Place in `sys_snmp`.
    SysSnmp,
}

const SINGLETON_ROUTES: &[RouteRow<SingletonRoute>] = &[
    (
        ("apm", "report default-report"),
        SingletonRoute::ApmReportDefaultReport,
    ),
    (
        ("auth", "login-failures"),
        SingletonRoute::AuthLoginFailures,
    ),
    (("auth", "password"), SingletonRoute::AuthPassword),
    (
        ("auth", "password-policy"),
        SingletonRoute::AuthPasswordPolicy,
    ),
    (("auth", "remote-role"), SingletonRoute::AuthRemoteRole),
    (("auth", "remote-user"), SingletonRoute::AuthRemoteUser),
    (("auth", "source"), SingletonRoute::AuthSource),
    (
        ("gtm", "global-settings general"),
        SingletonRoute::GtmGlobalSettingsGeneral,
    ),
    (
        ("gtm", "global-settings load-balancing"),
        SingletonRoute::GtmGlobalSettingsLoadBalancing,
    ),
    (
        ("gtm", "global-settings metrics"),
        SingletonRoute::GtmGlobalSettingsMetrics,
    ),
    (
        ("gtm", "global-settings metrics-exclusions"),
        SingletonRoute::GtmGlobalSettingsMetricsExclusions,
    ),
    (
        ("ltm", "dns analytics global-settings"),
        SingletonRoute::LtmDnsAnalyticsGlobalSettings,
    ),
    (
        ("ltm", "dns cache global-settings"),
        SingletonRoute::LtmDnsCacheGlobalSettings,
    ),
    (
        ("security", "firewall config-change-log"),
        SingletonRoute::SecurityFirewallConfigChangeLog,
    ),
    (
        ("security", "firewall global-fqdn-policy"),
        SingletonRoute::SecurityFirewallGlobalFqdnPolicy,
    ),
    (
        ("security", "firewall global-rules"),
        SingletonRoute::SecurityFirewallGlobalRules,
    ),
    (
        ("security", "firewall management-ip-rules"),
        SingletonRoute::SecurityFirewallManagementIpRules,
    ),
    (
        ("security", "firewall on-demand-compilation"),
        SingletonRoute::SecurityFirewallOnDemandCompilation,
    ),
    (
        ("security", "firewall on-demand-rule-deploy"),
        SingletonRoute::SecurityFirewallOnDemandRuleDeploy,
    ),
    (
        ("security", "firewall uuid-default-autogenerate"),
        SingletonRoute::SecurityFirewallUuidDefaultAutogenerate,
    ),
    (
        ("security", "ip-intelligence global-policy"),
        SingletonRoute::SecurityIpIntelligenceGlobalPolicy,
    ),
    (
        ("security", "packet-filter default-rules"),
        SingletonRoute::SecurityPacketFilterDefaultRules,
    ),
    (("sys", "dns"), SingletonRoute::SysDns),
    (
        ("sys", "global-settings"),
        SingletonRoute::SysGlobalSettings,
    ),
    (("sys", "ntp"), SingletonRoute::SysNtp),
    (("sys", "snmp"), SingletonRoute::SysSnmp),
];

/// Typed `ltm` dispatch routes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LtmRoute {
    /// Place in `ltm_auth_crldp_servers`.
    LtmAuthCrldpServers,
    /// Place in `ltm_auth_kerberos_delegations`.
    LtmAuthKerberosDelegations,
    /// Place in `ltm_auth_ldap`.
    LtmAuthLdap,
    /// Place in `ltm_auth_ocsp_responders`.
    LtmAuthOcspResponders,
    /// Place in `ltm_auth_profiles`.
    LtmAuthProfiles,
    /// Place in `ltm_auth_radius`.
    LtmAuthRadius,
    /// Place in `ltm_auth_radius_servers`.
    LtmAuthRadiusServers,
    /// Place in `ltm_auth_ssl_cc_ldap`.
    LtmAuthSslCcLdap,
    /// Place in `ltm_auth_ssl_crldp`.
    LtmAuthSslCrldp,
    /// Place in `ltm_auth_ssl_ocsp`.
    LtmAuthSslOcsp,
    /// Place in `ltm_auth_tacacs`.
    LtmAuthTacacs,
    /// Place in `ltm_mr_diameter_peers`.
    LtmMrDiameterPeers,
    /// Place in `ltm_mr_diameter_profile_router`.
    LtmMrDiameterProfileRouter,
    /// Place in `ltm_mr_diameter_profile_session`.
    LtmMrDiameterProfileSession,
    /// Place in `ltm_mr_diameter_routes`.
    LtmMrDiameterRoutes,
    /// Place in `ltm_mr_diameter_transport_config`.
    LtmMrDiameterTransportConfig,
    /// Place in `ltm_mr_generic_peers`.
    LtmMrGenericPeers,
    /// Place in `ltm_mr_generic_protocols`.
    LtmMrGenericProtocols,
    /// Place in `ltm_mr_generic_routes`.
    LtmMrGenericRoutes,
    /// Place in `ltm_mr_generic_routers`.
    LtmMrGenericRouters,
    /// Place in `ltm_mr_generic_transport_config`.
    LtmMrGenericTransportConfig,
    /// Place in `ltm_mr_mqtt_peers`.
    LtmMrMqttPeers,
    /// Place in `ltm_mr_mqtt_profile_router`.
    LtmMrMqttProfileRouter,
    /// Place in `ltm_mr_mqtt_profile_session`.
    LtmMrMqttProfileSession,
    /// Place in `ltm_mr_mqtt_routes`.
    LtmMrMqttRoutes,
    /// Place in `ltm_mr_mqtt_transport_config`.
    LtmMrMqttTransportConfig,
    /// Place in `ltm_mr_sip_peers`.
    LtmMrSipPeers,
    /// Place in `ltm_mr_sip_profile_router`.
    LtmMrSipProfileRouter,
    /// Place in `ltm_mr_sip_profile_session`.
    LtmMrSipProfileSession,
    /// Place in `ltm_mr_sip_routes`.
    LtmMrSipRoutes,
    /// Place in `ltm_mr_sip_transport_config`.
    LtmMrSipTransportConfig,
}

const LTM_ROUTES: &[RouteRow<LtmRoute>] = &[
    (("ltm", "auth crldp-server"), LtmRoute::LtmAuthCrldpServers),
    (
        ("ltm", "auth kerberos-delegation"),
        LtmRoute::LtmAuthKerberosDelegations,
    ),
    (("ltm", "auth ldap"), LtmRoute::LtmAuthLdap),
    (
        ("ltm", "auth ocsp-responder"),
        LtmRoute::LtmAuthOcspResponders,
    ),
    (("ltm", "auth profile"), LtmRoute::LtmAuthProfiles),
    (("ltm", "auth radius"), LtmRoute::LtmAuthRadius),
    (
        ("ltm", "auth radius-server"),
        LtmRoute::LtmAuthRadiusServers,
    ),
    (("ltm", "auth ssl-cc-ldap"), LtmRoute::LtmAuthSslCcLdap),
    (("ltm", "auth ssl-crldp"), LtmRoute::LtmAuthSslCrldp),
    (("ltm", "auth ssl-ocsp"), LtmRoute::LtmAuthSslOcsp),
    (("ltm", "auth tacacs"), LtmRoute::LtmAuthTacacs),
    (
        ("ltm", "message-routing diameter peer"),
        LtmRoute::LtmMrDiameterPeers,
    ),
    (
        ("ltm", "message-routing diameter profile router"),
        LtmRoute::LtmMrDiameterProfileRouter,
    ),
    (
        ("ltm", "message-routing diameter profile session"),
        LtmRoute::LtmMrDiameterProfileSession,
    ),
    (
        ("ltm", "message-routing diameter route"),
        LtmRoute::LtmMrDiameterRoutes,
    ),
    (
        ("ltm", "message-routing diameter transport-config"),
        LtmRoute::LtmMrDiameterTransportConfig,
    ),
    (
        ("ltm", "message-routing generic peer"),
        LtmRoute::LtmMrGenericPeers,
    ),
    (
        ("ltm", "message-routing generic protocol"),
        LtmRoute::LtmMrGenericProtocols,
    ),
    (
        ("ltm", "message-routing generic route"),
        LtmRoute::LtmMrGenericRoutes,
    ),
    (
        ("ltm", "message-routing generic router"),
        LtmRoute::LtmMrGenericRouters,
    ),
    (
        ("ltm", "message-routing generic transport-config"),
        LtmRoute::LtmMrGenericTransportConfig,
    ),
    (
        ("ltm", "message-routing mqtt peer"),
        LtmRoute::LtmMrMqttPeers,
    ),
    (
        ("ltm", "message-routing mqtt profile router"),
        LtmRoute::LtmMrMqttProfileRouter,
    ),
    (
        ("ltm", "message-routing mqtt profile session"),
        LtmRoute::LtmMrMqttProfileSession,
    ),
    (
        ("ltm", "message-routing mqtt route"),
        LtmRoute::LtmMrMqttRoutes,
    ),
    (
        ("ltm", "message-routing mqtt transport-config"),
        LtmRoute::LtmMrMqttTransportConfig,
    ),
    (("ltm", "message-routing sip peer"), LtmRoute::LtmMrSipPeers),
    (
        ("ltm", "message-routing sip profile router"),
        LtmRoute::LtmMrSipProfileRouter,
    ),
    (
        ("ltm", "message-routing sip profile session"),
        LtmRoute::LtmMrSipProfileSession,
    ),
    (
        ("ltm", "message-routing sip route"),
        LtmRoute::LtmMrSipRoutes,
    ),
    (
        ("ltm", "message-routing sip transport-config"),
        LtmRoute::LtmMrSipTransportConfig,
    ),
];
