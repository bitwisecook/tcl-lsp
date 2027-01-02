# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

# Two images from the released Linux binaries:
#   cli  the `tcl` command alone: no shell, no package manager
#   dev  a shell, Tcl 8.6 and 9.0, Tcllib, and tcl, tcl-mcp, tcl-lsp-server
#
# scripts/release/container_images.sh builds them. Its build context holds
# linux/<arch>/<binary>, LICENSE, and THIRD-PARTY-NOTICES.txt; nothing is compiled here.

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd AS cli
ARG TARGETARCH
COPY LICENSE THIRD-PARTY-NOTICES.txt /usr/share/doc/tcl-lsp/
COPY --chmod=0755 linux/${TARGETARCH}/tcl /usr/local/bin/tcl
USER 65532:65532
WORKDIR /work
ENTRYPOINT ["/usr/local/bin/tcl"]

FROM docker.io/library/ubuntu:26.04@sha256:a8417def3fc37c2d8cf513fe69ef871d415a45a27847779fae461c5047710edd AS dev
ARG TARGETARCH
ARG UBUNTU_SNAPSHOT
# The Ubuntu image has no trust store, and the snapshot archive is HTTPS only.
# apt looks for hashed certificates, so point it at the bundle.
COPY --from=cli /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
RUN set -eu; \
    export DEBIAN_FRONTEND=noninteractive; \
    ca=Acquire::https::CAInfo=/etc/ssl/certs/ca-certificates.crt; \
    apt-get update -o "$ca" --snapshot "$UBUNTU_SNAPSHOT"; \
    apt-get install -y --no-install-recommends -o "$ca" --snapshot "$UBUNTU_SNAPSHOT" \
        ca-certificates curl git less make tcl tcl8.6 tcl9.0 tcllib; \
    rm -rf /var/lib/apt/lists/* /var/cache/apt/* /var/cache/ldconfig/aux-cache \
        /var/log/apt /var/log/dpkg.log /var/log/alternatives.log
COPY LICENSE THIRD-PARTY-NOTICES.txt /usr/share/doc/tcl-lsp/
COPY --chmod=0755 linux/${TARGETARCH}/ /usr/local/bin/
USER ubuntu
WORKDIR /work
CMD ["/bin/bash"]
