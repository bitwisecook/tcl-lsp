# KCS: How do I lint Tcl or iRules in a container?

> **Audience:** User
> **Type:** How-To

## Applies to

tcl-lsp CLI

## Question

How do I run the `tcl` command in CI without installing it?

## Before you start

- Docker, or another container engine, on x86-64 or arm64.
- The release you want. Each image is tagged with its version only, such as
  `2.2.8`. There is no `latest`.

## Answer

### Check a project

Mount the project at `/work` and pass `tcl` arguments:

```sh
docker run --rm -v "$PWD:/work:ro" ghcr.io/bitwisecook/tcl-lsp-cli:2.2.8 lint src
```

The image holds the `tcl` binary and the libraries it needs. It has no shell
and runs as an ordinary user, not root. A linter needs neither the network nor
a writable disk, so you can take both away:

```sh
docker run --rm --network=none --read-only --cap-drop=ALL \
    -v "$PWD:/work:ro" ghcr.io/bitwisecook/tcl-lsp-cli:2.2.8 lint src
```

### Write files back

`tcl format -o` writes a file. Mount the project writable and run as yourself:

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" \
    ghcr.io/bitwisecook/tcl-lsp-cli:2.2.8 format src/app.tcl -o src/app.tcl
```

### Use it as a CI job image

GitHub Actions, GitLab CI, and similar services run your steps with a shell.
Use the developer image there. It has Bash, Git, Make, `tclsh8.6`,
`tclsh9.0`, Tcllib, `tcl`, `tcl-mcp`, and `tcl-lsp-server`:

```yaml
lint:
  image: ghcr.io/bitwisecook/tcl-lsp-dev:2.2.8
  script:
    - tcl lint src
```

GitHub Actions writes its own files into the container. Add
`options: --user root` to the job's `container:` there.

## How to tell it worked

A clean project exits with status 0. A project with findings lists them and
exits with status 1:

```text
$ docker run --rm -v "$PWD:/work:ro" ghcr.io/bitwisecook/tcl-lsp-cli:2.2.8 lint bad.tcl
/work/bad.tcl:1:13: hint    W214     Parameter 'name' of proc '::greet' is unused
/work/bad.tcl:2:17: warning W210     Variable 'nmae' is read before it is set
diagnostics=2 across 1 input(s)
```

To check that an image came from this project's release workflow:

```sh
gh attestation verify --owner bitwisecook \
    oci://ghcr.io/bitwisecook/tcl-lsp-cli:2.2.8
```

## Related

- [KCS index](README.md)
- [Glossary](../GLOSSARY.md)
- [How to containerise a Tcl project](kcs-howto-containerise-a-tcl-project.md)
  — put your own program in an image.
- [CLI installation](../../INSTALL-cli.md)
