"""Ad-hoc slot-1 experiment: exp_slot1.py EVENT 'call' 'profiles' 'traffic' [setup-file]"""

import sys
import time

import lab

ev, call, profiles, traffic = sys.argv[1:5]
setup = ""
if len(sys.argv) > 5:
    with open(sys.argv[5]) as source:
        setup = source.read()
P, PORT = "bnc1_x", 19931
pool = f"/Common/{P}pool"
objs = []
try:
    print(
        lab.load(
            f"ltm pool {pool} {{ members {{ {lab.CLIENT_ADDR}:{lab.BACKEND_PORT} {{ address {lab.CLIENT_ADDR} }} }} monitor none }}\n"
        )
    )
    if setup:
        print(lab.load(setup))
    rule = f'when {ev} {{ set rc [catch {{ {call} }} r]; log local0. "BNCx1|$rc|[string range $r 0 160]|end" }}\n'
    print(lab.load(f"ltm rule /Common/{P}r {{\n{rule}\n}}\n"))
    print(
        lab.load(
            f"ltm virtual /Common/{P}vs {{ destination {lab.VIP}:{PORT} mask 255.255.255.255 ip-protocol tcp profiles {{ {profiles} }} pool {pool} source-address-translation {{ type automap }} rules {{ /Common/{P}r }} }}\n"
        )
    )
    time.sleep(1)
    print(
        lab.client(
            traffic.replace("@PORT@", str(PORT)).replace("@VIP@", lab.VIP)
        ).stdout[:600]
    )
    time.sleep(3)
    print(lab.bigip("grep -h 'BNCx1' /var/log/ltm | tail -4").stdout)
finally:
    print(
        lab.delete(
            ("ltm virtual", f"/Common/{P}vs"),
            ("ltm rule", f"/Common/{P}r"),
            ("ltm pool", pool),
        )
    )
