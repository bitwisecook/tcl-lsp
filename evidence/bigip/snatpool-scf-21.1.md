# An `ltm snatpool` block loaded on 21.1

Measured on 28 November 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26. Answers the snatpool part
of bigip-name-checks section 6 item 24 (TS-06, `scf_loader_stores_parsed_snatpool_members`); question file
[ts06-loader-modifiers](questions/ts06-loader-modifiers.md).

Merged with `tmsh load sys config merge file` (exit status 0):

```text
ltm snatpool /Common/bnc_snat {
    members {
        192.0.2.30
        192.0.2.31
    }
}
```

Readback:

```text
ltm snatpool bnc_snat {
    members {
        192.0.2.30
        192.0.2.31
    }
}
ltm snat-translation 192.0.2.30 { address 192.0.2.30 inherited-traffic-group true traffic-group traffic-group-1 }
ltm snat-translation 192.0.2.31 { address 192.0.2.31 inherited-traffic-group true traffic-group traffic-group-1 }
```

Both members are stored as written, and loading the snatpool also created one `ltm snat-translation` object per member
address. The snatpool and translations were deleted and proved absent (clean); the configuration was never saved.
