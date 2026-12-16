# BIG-IP 21.1.0.1 iControl REST transaction lab

Captured on 2026-12-08 against the standalone BIG-IP **21.1.0.1 build 0.0.26** lab over the authenticated HTTPS management listener. The fixture was one disposable iRule and one disabled TCP virtual in `/Common`, with the iRule attached to the virtual. The virtual used a documentation-range address with ARP and ICMP echo disabled. Each HTTP request used a separate connection. The competing PATCH used the same temporary account and omitted the coordination header.

Both queued-write tests committed successfully and changed **both objects**. The stale `generation` in the queued iRule JSON was preserved in the queue and did not reject the commit. Neither object GET returned an `ETag`. The queued PATCH with a deliberately nonmatching `If-Match` value also returned HTTP 200, and the transaction reached `COMPLETED`.

| Run | iRule at queue | iRule just before commit | iRule after | Virtual before → after | Submit and terminal GET |
| --- | --- | --- | --- | --- | --- |
| control | 115607 | 115607 | 115610 | 115609 → 115610 | 200 / COMPLETED |
| generation | 115610 | 115611 | 115612 | 115610 → 115612 | 200 / COMPLETED |
| if-match | 115612 | 115613 | 115614 | 115612 → 115614 | 200 / COMPLETED |

Request blocks show the lab headers relevant to the test. Authentication and cookie values are removed. Device-emitted response headers are shown for both baseline object GETs. Most other blocks show selected JSON fields. The original `Content-Length` refers to the wire body before excerpts and redaction.

## 1. Control transaction

The baseline GETs show the initial state before any queued changes.


```http
> GET /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b

< HTTP/1.1 200 OK
< Date: Tue, 08 Dec 2026 18:05:52 GMT
< Server: Jetty(9.4.53.v20231009)
< Set-Cookie: <redacted>
< Set-Cookie: <redacted>
< X-Frame-Options: SAMEORIGIN
< Strict-Transport-Security: max-age=16070400; includeSubDomains
< Content-Type: application/json;charset=utf-8
< Allow: 
< Pragma: no-cache
< Cache-Control: no-store
< Cache-Control: no-cache
< Cache-Control: must-revalidate
< Expires: -1
< Content-Length: 317
< X-Content-Type-Options: nosniff
< X-XSS-Protection: 1; mode=block
< Content-Security-Policy: default-src 'self' https://sentinel.whitehatsec.com https://sentinel.whitehatsec.eu https://api.ctscloud.com https://key.ctscloud.com 'unsafe-inline' 'unsafe-eval' data: blob:; img-src 'self' data: https://sentinel.whitehatsec.com https://sentinel.whitehatsec.eu https://api.ctscloud.com https://key.ctscloud.com http://127.4.1.1 http://127.4.2.1
<
< {"kind": "tm:ltm:rule:rulestate", "fullPath": "/Common/resttxn_rule_8eec0c5b", "generation": 115607, "apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"initial\"\n}", "selfLink": "https://localhost/mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b?ver=21.1.0.1"}

> GET /mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b

< HTTP/1.1 200 OK
< Date: Tue, 08 Dec 2026 18:05:52 GMT
< Server: Jetty(9.4.53.v20231009)
< Set-Cookie: <redacted>
< Set-Cookie: <redacted>
< X-Frame-Options: SAMEORIGIN
< Strict-Transport-Security: max-age=16070400; includeSubDomains
< Content-Type: application/json;charset=utf-8
< Allow: 
< X-F5-Api-Status: DEPRECATED_PROPERTY
< Pragma: no-cache
< Cache-Control: no-store
< Cache-Control: no-cache
< Cache-Control: must-revalidate
< Expires: -1
< Content-Length: 1475
< X-Content-Type-Options: nosniff
< X-XSS-Protection: 1; mode=block
< Content-Security-Policy: default-src 'self' https://sentinel.whitehatsec.com https://sentinel.whitehatsec.eu https://api.ctscloud.com https://key.ctscloud.com 'unsafe-inline' 'unsafe-eval' data: blob:; img-src 'self' data: https://sentinel.whitehatsec.com https://sentinel.whitehatsec.eu https://api.ctscloud.com https://key.ctscloud.com http://127.4.1.1 http://127.4.2.1
<
< {"kind": "tm:ltm:virtual:virtualstate", "fullPath": "/Common/resttxn_vs_8eec0c5b", "generation": 115609, "description": "initial", "disabled": true, "destination": "/Common/192.0.2.81:49199", "rules": ["/Common/resttxn_rule_8eec0c5b"], "selfLink": "https://localhost/mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b?ver=21.1.0.1"}
```

The create returned `STARTED`. Both PATCHes returned queue records. Independent GETs before submission still showed the baseline state.


```http
> POST /mgmt/tm/transaction
>
> {}

< HTTP/1.1 200 OK
<
< {"transId": 1796753152611753, "state": "STARTED", "failureReason": "", "validateOnly": false, "asyncExecution": false}

> PATCH /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b
> X-F5-REST-Coordination-Id: 1796753152611753
>
> {"apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"control queued\"\n}"}

< HTTP/1.1 200 OK
<
< {"method": "PATCH", "uri": "https://localhost/mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b", "body": {"apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"control queued\"\n}"}, "evalOrder": 1, "commandId": 1}

> PATCH /mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b
> X-F5-REST-Coordination-Id: 1796753152611753
>
> {"description": "control queued"}

< HTTP/1.1 200 OK
<
< {"method": "PATCH", "uri": "https://localhost/mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b", "body": {"description": "control queued"}, "evalOrder": 2, "commandId": 2}

> GET /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b

< HTTP/1.1 200 OK
<
< {"generation": 115607, "apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"initial\"\n}"}

> GET /mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b

< HTTP/1.1 200 OK
<
< {"generation": 115609, "description": "initial"}
```

Submitting `{"state":"VALIDATING"}` without the coordination header returned `COMPLETED`. A subsequent GET confirmed the terminal state. Both readbacks showed the queued values.


```http
> PATCH /mgmt/tm/transaction/1796753152611753
>
> {"state": "VALIDATING"}

< HTTP/1.1 200 OK
<
< {"transId": 1796753152611753, "state": "COMPLETED", "failureReason": "", "validateOnly": false, "asyncExecution": false}

> GET /mgmt/tm/transaction/1796753152611753

< HTTP/1.1 200 OK
<
< {"transId": 1796753152611753, "state": "COMPLETED", "failureReason": "", "validateOnly": false, "asyncExecution": false}

> GET /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b

< HTTP/1.1 200 OK
<
< {"kind": "tm:ltm:rule:rulestate", "fullPath": "/Common/resttxn_rule_8eec0c5b", "generation": 115610, "apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"control queued\"\n}", "selfLink": "https://localhost/mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b?ver=21.1.0.1"}

> GET /mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b

< HTTP/1.1 200 OK
<
< {"kind": "tm:ltm:virtual:virtualstate", "fullPath": "/Common/resttxn_vs_8eec0c5b", "generation": 115610, "description": "control queued", "disabled": true, "destination": "/Common/192.0.2.81:49199", "rules": ["/Common/resttxn_rule_8eec0c5b"], "selfLink": "https://localhost/mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b?ver=21.1.0.1"}
```

## 2. Stale generation in the queued body

The iRule PATCH included its current generation, `115610`, and the queue echoed it. The direct competing PATCH advanced the rule to `115611` while the virtual stayed at `115610`. The commit applied the queued rule over the competing edit and updated the virtual too.


```http
> POST /mgmt/tm/transaction
>
> {}

< HTTP/1.1 200 OK
<
< {"transId": 1796753153078554, "state": "STARTED", "failureReason": "", "validateOnly": false, "asyncExecution": false}

> PATCH /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b
> X-F5-REST-Coordination-Id: 1796753153078554
>
> {"apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"generation queued\"\n}", "generation": 115610}

< HTTP/1.1 200 OK
<
< {"method": "PATCH", "uri": "https://localhost/mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b", "body": {"apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"generation queued\"\n}", "generation": 115610}, "evalOrder": 1, "commandId": 1}

> PATCH /mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b
> X-F5-REST-Coordination-Id: 1796753153078554
>
> {"description": "generation queued"}

< HTTP/1.1 200 OK
<
< {"method": "PATCH", "uri": "https://localhost/mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b", "body": {"description": "generation queued"}, "evalOrder": 2, "commandId": 2}

> PATCH /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b
>
> {"apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"generation competing\"\n}"}

< HTTP/1.1 200 OK
<
< {"kind": "tm:ltm:rule:rulestate", "fullPath": "/Common/resttxn_rule_8eec0c5b", "generation": 115611, "apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"generation competing\"\n}", "selfLink": "https://localhost/mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b?ver=21.1.0.1"}

> GET /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b

< HTTP/1.1 200 OK
<
< {"generation": 115611, "apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"generation competing\"\n}"}

> GET /mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b

< HTTP/1.1 200 OK
<
< {"generation": 115610, "description": "control queued"}

> PATCH /mgmt/tm/transaction/1796753153078554
>
> {"state": "VALIDATING"}

< HTTP/1.1 200 OK
<
< {"transId": 1796753153078554, "state": "COMPLETED", "failureReason": "", "validateOnly": false, "asyncExecution": false}

> GET /mgmt/tm/transaction/1796753153078554

< HTTP/1.1 200 OK
<
< {"transId": 1796753153078554, "state": "COMPLETED", "failureReason": "", "validateOnly": false, "asyncExecution": false}

> GET /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b

< HTTP/1.1 200 OK
<
< {"kind": "tm:ltm:rule:rulestate", "fullPath": "/Common/resttxn_rule_8eec0c5b", "generation": 115612, "apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"generation queued\"\n}", "selfLink": "https://localhost/mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b?ver=21.1.0.1"}

> GET /mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b

< HTTP/1.1 200 OK
<
< {"kind": "tm:ltm:virtual:virtualstate", "fullPath": "/Common/resttxn_vs_8eec0c5b", "generation": 115612, "description": "generation queued", "disabled": true, "destination": "/Common/192.0.2.81:49199", "rules": ["/Common/resttxn_rule_8eec0c5b"], "selfLink": "https://localhost/mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b?ver=21.1.0.1"}
```

## 3. If-Match on the queued PATCH

The iRule and virtual baseline GETs returned HTTP 200 without an `ETag`, so there was no server-issued validator to replay. This run supplied the synthetic strong validator `"lab-nonmatching-tag"` on the **queued iRule PATCH**. The queue returned HTTP 200 with a regular command record. The response from `GET /commands` exposed the method, URI, body and order for each command and did not expose request headers. The submit and terminal GET both returned HTTP 200 with `COMPLETED`. No HTTP 412 or other precondition error was returned in this run.


```http
> GET /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b

< HTTP/1.1 200 OK
< Date: Tue, 08 Dec 2026 18:05:53 GMT
< Server: Jetty(9.4.53.v20231009)
< Set-Cookie: <redacted>
< Set-Cookie: <redacted>
< X-Frame-Options: SAMEORIGIN
< Strict-Transport-Security: max-age=16070400; includeSubDomains
< Content-Type: application/json;charset=utf-8
< Allow: 
< Pragma: no-cache
< Cache-Control: no-store
< Cache-Control: no-cache
< Cache-Control: must-revalidate
< Expires: -1
< Content-Length: 327
< X-Content-Type-Options: nosniff
< X-XSS-Protection: 1; mode=block
< Content-Security-Policy: default-src 'self' https://sentinel.whitehatsec.com https://sentinel.whitehatsec.eu https://api.ctscloud.com https://key.ctscloud.com 'unsafe-inline' 'unsafe-eval' data: blob:; img-src 'self' data: https://sentinel.whitehatsec.com https://sentinel.whitehatsec.eu https://api.ctscloud.com https://key.ctscloud.com http://127.4.1.1 http://127.4.2.1
<
< {"generation": 115612, "apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"generation queued\"\n}"}

> POST /mgmt/tm/transaction
>
> {}

< HTTP/1.1 200 OK
<
< {"transId": 1796753153469333, "state": "STARTED", "failureReason": "", "validateOnly": false, "asyncExecution": false}

> PATCH /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b
> X-F5-REST-Coordination-Id: 1796753153469333
> If-Match: "lab-nonmatching-tag"
>
> {"apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"if-match queued\"\n}"}

< HTTP/1.1 200 OK
<
< {"method": "PATCH", "uri": "https://localhost/mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b", "body": {"apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"if-match queued\"\n}"}, "evalOrder": 1, "commandId": 1}

> PATCH /mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b
> X-F5-REST-Coordination-Id: 1796753153469333
>
> {"description": "if-match queued"}

< HTTP/1.1 200 OK
<
< {"method": "PATCH", "uri": "https://localhost/mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b", "body": {"description": "if-match queued"}, "evalOrder": 2, "commandId": 2}

> PATCH /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b
>
> {"apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"if-match competing\"\n}"}

< HTTP/1.1 200 OK
<
< {"kind": "tm:ltm:rule:rulestate", "fullPath": "/Common/resttxn_rule_8eec0c5b", "generation": 115613, "apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"if-match competing\"\n}", "selfLink": "https://localhost/mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b?ver=21.1.0.1"}

> GET /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b

< HTTP/1.1 200 OK
<
< {"generation": 115613, "apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"if-match competing\"\n}"}

> GET /mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b

< HTTP/1.1 200 OK
<
< {"generation": 115612, "description": "generation queued"}

> PATCH /mgmt/tm/transaction/1796753153469333
>
> {"state": "VALIDATING"}

< HTTP/1.1 200 OK
<
< {"transId": 1796753153469333, "state": "COMPLETED", "failureReason": "", "validateOnly": false, "asyncExecution": false}

> GET /mgmt/tm/transaction/1796753153469333

< HTTP/1.1 200 OK
<
< {"transId": 1796753153469333, "state": "COMPLETED", "failureReason": "", "validateOnly": false, "asyncExecution": false}

> GET /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b

< HTTP/1.1 200 OK
<
< {"kind": "tm:ltm:rule:rulestate", "fullPath": "/Common/resttxn_rule_8eec0c5b", "generation": 115614, "apiAnonymous": "when CLIENT_ACCEPTED {\n    set txn_lab_marker \"if-match queued\"\n}", "selfLink": "https://localhost/mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b?ver=21.1.0.1"}

> GET /mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b

< HTTP/1.1 200 OK
<
< {"kind": "tm:ltm:virtual:virtualstate", "fullPath": "/Common/resttxn_vs_8eec0c5b", "generation": 115614, "description": "if-match queued", "disabled": true, "destination": "/Common/192.0.2.81:49199", "rules": ["/Common/resttxn_rule_8eec0c5b"], "selfLink": "https://localhost/mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b?ver=21.1.0.1"}
```

These observations cover preconditions carried by queued iRule PATCHes on this build. They leave direct conditional PATCH behavior and other endpoint types untested.

## Cleanup

- `GET /mgmt/tm/ltm/virtual/~Common~resttxn_vs_8eec0c5b` returned HTTP 404 after cleanup.
- `GET /mgmt/tm/ltm/virtual-address/~Common~192.0.2.81` returned HTTP 404 after cleanup.
- `GET /mgmt/tm/ltm/rule/~Common~resttxn_rule_8eec0c5b` returned HTTP 404 after cleanup.
- All three transaction DELETEs returned HTTP 200.
- The temporary account was deleted, and a TMSH lookup confirmed it was absent.

The vendor lab describes the same create, coordinate, and submit sequence. [F5 REST transaction lab](https://clouddocs.f5.com/training/community/automation/html/class01/module1/lab6.html)
