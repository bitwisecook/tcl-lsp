# Item 16: `IP::client_addr` for a client in route domain 99

## Question

bigip-name-checks section 6 item 16: the registry colours `IP::client_addr` / `IP::remote_addr` as `IP_ADDRESS` (an address literal only). What do the address getters return for a client in a non-default route domain?

Filed under [taint-getter-colours](../bigip/questions/taint-getter-colours.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. A tagged VLAN `bnc_rdvlan` (tag 3999) was created on interface 1.0 (the single-NIC VE's data-plane interface; 1.1 is refused as a VLAN member in this mode) and put in route domain `bnc_rd` (id 99). The traffic host got `eth0.3999` with 10.99.0.80/24 and fd5b:6e63:99::80/64; tank's `vmbr0` is not VLAN-filtering and passes the tagged frames. Self IPs in route domain 99 could not be created on a single-NIC VE (`Cannot get device index for mgmt in rd99`), so the virtual servers `10.99.0.24%99:19912` and `fd5b:6e63:99::24%99.19912` (`tcp`, `http`, the rule below) were reached through the virtual address's own ARP. Everything (virtual servers, addresses, route domain, VLAN, the client sub-interface) was removed afterwards; `STEP` lines are the commands in order and the `IPV6-RETRY` lines a second, IPv6-only attempt.

IPv6 in route domain 99 could not be reached: with no self IP in the route domain, the client's neighbour solicitation for the virtual address was never answered (`INCOMPLETE`). A second NIC hot-added to the VM was ignored by TMM in single-NIC mode and was removed again; multi-NIC mode would move the lab's existing data plane, so it was not attempted.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
  set a [IP::client_addr]; binary scan $a H* h
  log local0. "BNCrd|[IP::version]|$a|$h|[IP::remote_addr]|[IP::local_addr]|[TCP::client_port]|rd=[ROUTE::domain]"
  HTTP::respond 200 content "$a"
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh load sys config merge file`, client traffic, `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOG tmm2[27574] BNCrd|4|10.99.0.80%99|31302e39392e302e3830253939|10.99.0.80%99|10.99.0.24%99|49440|rd=99
STEP APPLIANCE $ tmsh -q create net vlan /Common/bnc_rdvlan tag 3999 interfaces add { 1.0 { tagged } }
rc=0
STEP APPLIANCE $ tmsh -q create net route-domain /Common/bnc_rd id 99 vlans add { /Common/bnc_rdvlan }
rc=0
STEP APPLIANCE $ tmsh -q create net self /Common/bnc_rdself4 address 10.99.0.24%99/24 vlan /Common/bnc_rdvlan allow-service none traffic-group traffic-group-local-only
01070712:3: Cannot get device index for mgmt in rd99 - ioctl failed: No such device
rc=1
STEP APPLIANCE $ tmsh -q create net self /Common/bnc_rdself6 address fd5b:6e63:99::24%99/64 vlan /Common/bnc_rdvlan allow-service none traffic-group traffic-group-local-only
01070712:3: Cannot get device index for mgmt in rd99 - ioctl failed: No such device
rc=1
STEP CLIENT $ ip link add link eth0 name eth0.3999 type vlan id 3999 && ip addr add 10.99.0.80/24 dev eth0.3999 && ip -6 addr add fd5b:6e63:99::80/64 dev eth0.3999 && ip link set eth0.3999 up
rc=0
STEP LOAD rc=0⟦SPACE⟧
STEP CLIENT $ ping -c2 -W2 10.99.0.24 | tail -2
2 packets transmitted, 2 received, 0% packet loss, time 1051ms
rtt min/avg/max/mdev = 0.142/0.292/0.443/0.150 ms
rc=0
STEP CLIENT $ curl -sS -m5 -w ' HTTP=%{http_code}' http://10.99.0.24:19912/rd4; echo
10.99.0.80%99 HTTP=200
rc=0
STEP CLIENT $ sleep 2; curl -sS -m5 -g -w ' HTTP=%{http_code}' 'http://[fd5b:6e63:99::24]:19912/rd6'; echo
 HTTP=000
rc=0
STEP CLIENT $ ip link del eth0.3999; ip -br link | grep -c 3999 || true
0
rc=0
IPV6-RETRY APPLIANCE $ tmsh -q create net vlan /Common/bnc_rdvlan tag 3999 interfaces add { 1.0 { tagged } }
rc=0
IPV6-RETRY APPLIANCE $ tmsh -q create net route-domain /Common/bnc_rd id 99 vlans add { /Common/bnc_rdvlan }
rc=0
IPV6-RETRY CLIENT $ ip link add link eth0 name eth0.3999 type vlan id 3999 && ip -6 addr add fd5b:6e63:99::80/64 dev eth0.3999 && ip link set eth0.3999 up; sleep 3
rc=0
IPV6-RETRY LOAD rc=0
IPV6-RETRY APPLIANCE $ tmsh -q list ltm virtual-address /Common/fd5b:6e63:99::24%99 arp icmp-echo enabled
ltm virtual-address fd5b:6e63:99::24%99 {
    arp enabled
    enabled yes
    icmp-echo enabled
}
rc=0
IPV6-RETRY CLIENT $ ping -6 -c2 -W2 fd5b:6e63:99::24 | tail -2; ip -6 neigh show dev eth0.3999
2 packets transmitted, 0 received, 100% packet loss, time 1027ms

fd5b:6e63:99::24 INCOMPLETE⟦SPACE⟧
rc=0
IPV6-RETRY CLIENT $ curl -sS -m5 -g -w ' HTTP=%{http_code}' 'http://[fd5b:6e63:99::24]:19912/rd6'; echo
 HTTP=000
rc=0
IPV6-RETRY CLIENT $ ip link del eth0.3999
rc=0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
