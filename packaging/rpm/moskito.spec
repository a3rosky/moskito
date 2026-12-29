# Paquet RPM Fedora/RHEL pour Moskito — build :
#   1) ./packaging/rpm/build-rpm.sh   (crée l'archive puis rpmbuild si disponible,
#      sinon nfpm)
#   2) Sur Fedora : rpmbuild -bb packaging/rpm/moskito.spec \
#          --define "_sourcedir $PWD/packaging/dist" --define "_topdir /tmp/moskito-rpm"
#   3) Installation : dnf install ./moskito-0.1.0-1.x86_64.rpm

Name:           moskito
Version:        0.3.0
Release:        1%{?dist}
Summary:        Gestionnaire de connexions distantes multiplateforme (port de mRemoteNG)
License:        GPL-2.0-or-later
URL:            https://mremoteng.org/
Source0:        %{name}-%{version}-linux-x64.tar.gz
BuildArch:      x86_64
AutoReqProv:    no

# Application .NET autonome (self-contained) : aucun paquet dotnet requis.
# Outils externes invoqués par les protocoles, identiques au .deb :
#   - FreeRDP (xfreerdp3) pour RDP
#   - TigerVNC (vncviewer) pour VNC/ARD
#   - xdg-utils pour l'ouverture HTTP/HTTPS dans le navigateur
# Les librairies X11/fontconfig nécessaires à Avalonia font partie du
# socle Fedora (libX11, libICE, libSM, fontconfig).
Requires:       freerdp tigervnc xdg-utils

%description
Moskito est un gestionnaire de connexions distantes inspiré de mRemoteNG,
porté en application native multiplateforme (Linux, Windows) avec Avalonia.

Protocoles pris en charge :
  - SSH (terminal intégré)
  - RDP (via FreeRDP, fenêtre intégrée à l'onglet)
  - VNC/ARD (via TigerVNC)
  - HTTP/HTTPS (navigateur par défaut)
  - Telnet, Rlogin, RAW (terminal intégré)

Importe les fichiers de connexions confCons.xml de mRemoteNG (v2.5 à 2.9),
clair ou chiffrés par mot de passe maître, ainsi que les exports CSV
(Remote Desktop Manager, RustConn).

%prep
%setup -q

%build
# Binaires produits par `dotnet publish -c Release -r linux-x64 --self-contained` :
# rien à compiler ici.

%install
# L'archive contient déjà l'arborescence finale relative à la racine :
#   Moskito (+ dll/natifs), usr/bin/moskito, usr/share/applications, usr/share/icons
mkdir -p %{buildroot}
cp -a . %{buildroot}/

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

%files
%{_bindir}/moskito
%{_libdir}/moskito/
%{_datadir}/applications/moskito.desktop
%{_datadir}/icons/hicolor/48x48/apps/moskito.png
%{_datadir}/icons/hicolor/256x256/apps/moskito.png

%changelog
* Thu Nov 12 2026 Moskito project <moskito@localhost> - 0.1.0-1
- Paquet Fedora initial (RPM)
