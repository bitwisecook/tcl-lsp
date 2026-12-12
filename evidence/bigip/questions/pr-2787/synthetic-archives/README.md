# LAB-12 synthetic archive fixtures

These samples are generated from fabricated metadata and configuration with documentation addresses. The compressed assets contain no appliance backup data, private keys, session data or customer traffic.

| File | Layout |
| --- | --- |
| `synthetic.scf` | One Common pool and virtual |
| `synthetic.ucs` | Gzip tar with version metadata, Common config and a Tenant config |
| `synthetic.qkview` | Gzip tar with the same config and synthetic optional log and stats members |
| `synthetic-encrypted.ucs` | AES-256 symmetric OpenPGP wrapper for `synthetic.ucs`. The intentionally public fixture passphrase is `public-lab-fixture`. |
| `missing-config.ucs` | Metadata and a synthetic log without configuration |

The [verification transcript](verification.txt) records member listings, archive-backed plans, matching plaintext and decrypted UCS extracts, and errors for missing configuration and passphrase. The plan tests use the repository's checkout example with inline observations omitted. These are offline reader fixtures. See the [evidence index](../README.md#evidence-index) for native archive job and file worker observations.
