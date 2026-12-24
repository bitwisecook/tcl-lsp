# Does `CLIENTSSL_HANDSHAKE` fire again after `SSL::renegotiate` and see a variable from `HTTP_REQUEST`?

- **Status:** open
- **Asked by:** chunk 02, LAB (6); #3390
- **Waiting on it:** PR #3402, which keeps the store for this case
- **Releases wanted:** 21.x only; one release is enough

## Why it is asked

#3402 assumes that a handshake event may follow a request on the same connection.

## What is needed

A virtual server with `tcp`, `http` and a client-ssl profile that allows renegotiation, TLS 1.2 at most. Read `/var/log/ltm`, and record each line and each loader message word for word. A `tclsh` result does not answer this.

## Procedure

### A

```tcl
when HTTP_REQUEST { set v 1; HTTP::collect; SSL::renegotiate }
when CLIENTSSL_HANDSHAKE { if {[info exists v]} { log local0. "LABSSL again"; HTTP::release } }
```

- **Traffic:** One GET: `curl -sk --tls-max 1.2 https://VS/`.
- **Expected:** `LABSSL again`.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

Not answered yet. No line means only that a needless `set` stays. Lowest priority.

## Still open

All of it.
