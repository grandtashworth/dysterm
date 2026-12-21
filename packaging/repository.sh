#!/usr/bin/env bash
# Make the apt and dnf repository from the packages in dist/, signed with the
# secret key in $GNUPGHOME, and the two files that point a system at it.
#
#   packaging/repository.sh dist site https://grandtashworth.github.io/dysterm
#
# Needs apt-ftparchive (apt-utils), createrepo_c, rpmsign (rpm) and gpg.
# tests/repository.sh installs from what it makes.
set -euo pipefail
[ $# = 3 ] || { echo "usage: $0 DIST OUT URL" >&2; exit 2; }
dist=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
url=${3%/}
key=$(gpg --batch --list-secret-keys --with-colons | awk -F: '$1 == "fpr" { print $10; exit }')
[ -n "$key" ] || { echo "no secret key in ${GNUPGHOME:-~/.gnupg}" >&2; exit 1; }
sign() { gpg --batch --yes --local-user "$key" --digest-algo SHA512 "$@"; }

# apt: one suite, one component, signed both ways apt reads.
mkdir -p "$out/apt/pool/main" "$out/apt/dists/stable/main/binary-amd64"
cp "$dist"/*.deb "$out/apt/pool/main/"
(
  cd "$out/apt"
  apt-ftparchive packages pool/main > dists/stable/main/binary-amd64/Packages
  gzip -9nk dists/stable/main/binary-amd64/Packages
  # Written outside the directory it lists, so it does not list itself.
  apt-ftparchive \
    -o APT::FTPArchive::Release::Origin=Dysterm \
    -o APT::FTPArchive::Release::Label=Dysterm \
    -o APT::FTPArchive::Release::Suite=stable \
    -o APT::FTPArchive::Release::Codename=stable \
    -o APT::FTPArchive::Release::Architectures=amd64 \
    -o APT::FTPArchive::Release::Components=main \
    release dists/stable > Release
  mv Release dists/stable/Release
  sign --clearsign -o dists/stable/InRelease dists/stable/Release
  sign --armor --detach-sign -o dists/stable/Release.gpg dists/stable/Release
)

# dnf: the package and the metadata are both signed.
mkdir -p "$out/rpm"
cp "$dist"/*.rpm "$out/rpm/"
rpmsign --addsign --define "_gpg_name $key" --define "_gpg_digest_algo sha256" "$out"/rpm/*.rpm >/dev/null
createrepo_c --quiet --general-compress-type=gz "$out/rpm"
sign --armor --detach-sign -o "$out/rpm/repodata/repomd.xml.asc" "$out/rpm/repodata/repomd.xml"

# What a system needs to use it. The apt source carries the key inside it.
gpg --batch --armor --export-options export-minimal --export "$key" > "$out/dysterm.asc"
{
  printf 'Types: deb\nURIs: %s/apt\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By:\n' "$url"
  sed -e 's/^$/./' -e 's/^/ /' "$out/dysterm.asc"
} > "$out/dysterm.sources"
cat > "$out/dysterm.repo" <<EOF
[dysterm]
name=Dysterm
baseurl=$url/rpm
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=$url/dysterm.asc
EOF

version=$(sed -n 's/^Version: //p' "$out/apt/dists/stable/main/binary-amd64/Packages" | head -1)
cat > "$out/index.html" <<EOF
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Dysterm packages</title>
<style>
  body { background: #07090a; color: #e3e7df; font: 16px/1.6 ui-monospace, monospace; margin: 0; }
  main { max-width: 46rem; margin: 0 auto; padding: 3rem 1.5rem; }
  h1, h2 { color: #58ff80; letter-spacing: .2em; text-transform: uppercase; font-weight: normal; }
  h1 { font-size: 1.4rem; border-top: 6px solid; border-image: repeating-linear-gradient(45deg, #c8a000 0 10px, #151515 10px 20px) 6; padding-top: 1rem; }
  h2 { font-size: 1rem; margin-top: 2.5rem; }
  pre { background: #040505; border: 1px solid #343a3e; padding: 1rem; overflow-x: auto; color: #00c437; }
  a { color: #f0a640; }
  .dim { color: #a9b3a6; }
</style>
</head>
<body>
<main>
<h1>Dysterm packages</h1>
<p>Signed apt and dnf repository for <a href="https://github.com/${GITHUB_REPOSITORY:-grandtashworth/dysterm}">Dysterm</a>, for 64-bit Intel and AMD machines. Now at $version.</p>
<h2>Debian 12+, Ubuntu 24.04+</h2>
<pre>sudo wget -qO /etc/apt/sources.list.d/dysterm.sources $url/dysterm.sources
sudo apt update
sudo apt install dysterm</pre>
<h2>Fedora</h2>
<pre>sudo curl -fsSLo /etc/yum.repos.d/dysterm.repo $url/dysterm.repo
sudo dnf install dysterm</pre>
<p class="dim">Signing key: <a href="dysterm.asc">dysterm.asc</a>, fingerprint $key.</p>
</main>
</body>
</html>
EOF
echo "repository for $version in $out, signed by $key"
