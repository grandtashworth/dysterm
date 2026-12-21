#!/usr/bin/env bash
# Install Dysterm from the repository packaging/repository.sh made, with the
# files it made for users, and every signature checked. Run it in a throwaway
# container, as root:
#
#   docker run --rm -v "$PWD:/src:ro" fedora:45 bash /src/tests/repository.sh /src/site
set -euo pipefail
site=$1
fail() { echo "FAIL  $1"; exit 1; }
ok() { echo "ok    $1, at ${SECONDS}s"; }

# The same files, pointed at the copy here instead of the web.
if command -v apt-get >/dev/null; then
  export DEBIAN_FRONTEND=noninteractive
  sed "s|^URIs: .*/apt\$|URIs: file://$site/apt|" "$site/dysterm.sources" > /etc/apt/sources.list.d/dysterm.sources
  apt-get update -qq --error-on=any || fail "apt does not accept the repository"
  apt-get install -y -qq --no-install-recommends dysterm >/dev/null
  apt-cache policy dysterm | grep -q "file:$site/apt stable/main" || fail "it did not come from the repository"
else
  sed -e "s|^baseurl=.*|baseurl=file://$site/rpm|" -e "s|^gpgkey=.*|gpgkey=file://$site/dysterm.asc|" \
    "$site/dysterm.repo" > /etc/yum.repos.d/dysterm.repo
  dnf install -y -q --setopt=install_weak_deps=False dysterm >/tmp/dnf.log 2>&1 ||
    { cat /tmp/dnf.log; fail "dnf does not accept the repository"; }
  # gpgcheck=1 has checked it; this is that there was something to check.
  [ "$(rpm -q dysterm --qf '%{RSAHEADER:pgpsig}')" != "(none)" ] || fail "the package is not signed"
  [ "$(dnf repoquery -q --installed --qf '%{from_repo}' dysterm)" = dysterm ] || fail "it did not come from the repository"
fi
ok "installs from the repository, signed"
dysterm --version
