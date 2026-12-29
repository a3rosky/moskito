# Paquet RPM Fedora/RHEL pour Moskito (binaire Rust de crates/moskito-app).
#
# Construction : ./packaging/rust/build-linux.sh
#   (crée l'arborescence + l'archive source, puis appelle rpmbuild avec la
#   présente spec ; nfpm prend le relais si rpmbuild est absent).
#
# Manuellement :
#   rpmbuild -bb packaging/rust/moskito.spec \
#       --define "_sourcedir $PWD/packaging/dist" --define "_topdir /tmp/moskito-rpm" \
#       --define "moskito_version <version>"
#   avec dans _sourcedir : moskito-<version>-linux.tar.gz
#   (dossier interne moskito-<version> — requis par %setup).
#
# Installation : dnf install ./moskito-<version>-1.x86_64.rpm

# Version surchargeable par --define "moskito_version X" (le « - » d'un
# pré-release y est écrit « ~ », RPM n'acceptant pas « - » dans Version).
%{!?moskito_version: %global moskito_version 0.1.0}

# Pas de sous-paquet debuginfo : le binaire est strippé au build (profil Cargo
# `strip = "symbols"`) — sans cette directive, rpmbuild échoue sur un
# %files de debuginfo vide.
%global debug_package %{nil}

Name:           moskito
Version:        %{moskito_version}
Release:        1%{?dist}
Summary:        Gestionnaire de connexions distantes multiplateforme (port de mRemoteNG)
License:        GPL-2.0-or-later
URL:            https://github.com/a3rosky/moskito
Source0:        %{name}-%{version}-linux.tar.gz

Requires:       webkit2gtk4.1 gtk3 xdg-utils

%description
Moskito est un gestionnaire de connexions distantes inspiré de mRemoteNG,
porté en application native multiplateforme (Linux, Windows) en Rust.

Protocoles pris en charge :
  - SSH et Telnet (terminal intégré)
  - RDP (client embarqué)

Importe les fichiers de connexions confCons.xml de mRemoteNG (v2.5 à v2.9),
clair ou chiffrés par mot de passe maître, ainsi que les exports CSV
(Remote Desktop Manager, RustConn).

%prep
%setup -q

%build
# Binaire produit par `cargo build --release -p moskito-app` (profil release
# déjà strié) : rien à compiler ici.

%install
# L'archive contient l'arborescence finale relative à la racine :
#   usr/lib/moskito/Moskito, usr/bin/moskito, usr/share/applications,
#   usr/share/icons/hicolor (48 et 256 px). Seul usr/ est installé à la racine
#   — le reste de l'archive (LICENSE…) passe par les chemins RPM dédiés.
mkdir -p %{buildroot}
cp -a usr %{buildroot}/
install -Dm644 LICENSE %{buildroot}%{_datadir}/licenses/moskito/LICENSE
install -Dm644 GPL-3.0.txt %{buildroot}%{_datadir}/licenses/moskito/GPL-3.0.txt
install -Dm644 THIRD-PARTY-LICENSES.txt %{buildroot}%{_datadir}/licenses/moskito/THIRD-PARTY-LICENSES.txt

%post
if [ -x /usr/bin/update-desktop-database ]; then
    /usr/bin/update-desktop-database -q /usr/share/applications || :
fi
if [ -x /usr/bin/gtk-update-icon-cache ]; then
    /usr/bin/gtk-update-icon-cache -q -t /usr/share/icons/hicolor || :
fi

%postun
if [ -x /usr/bin/update-desktop-database ]; then
    /usr/bin/update-desktop-database -q /usr/share/applications || :
fi
if [ -x /usr/bin/gtk-update-icon-cache ]; then
    /usr/bin/gtk-update-icon-cache -q -t /usr/share/icons/hicolor || :
fi

# Chemins explicites : /usr/lib (et non %{_libdir} = /usr/lib64 sur Fedora),
# l'arborescence étant identique à celle du .deb.
%files
/usr/bin/moskito
/usr/lib/moskito/
%{_datadir}/applications/moskito.desktop
%{_datadir}/icons/hicolor/48x48/apps/moskito.png
%{_datadir}/icons/hicolor/256x256/apps/moskito.png
%{_datadir}/licenses/moskito/LICENSE
%{_datadir}/licenses/moskito/GPL-3.0.txt
%{_datadir}/licenses/moskito/THIRD-PARTY-LICENSES.txt

%changelog
* Wed Nov 18 2026 Moskito project <moskito@localhost> - 0.1.0-1
- Paquet Fedora initial (binaire Rust)
