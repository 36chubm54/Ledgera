# Packs the tree other_packages.py prepares from the .deb; nothing is compiled here.
Name:           ledgera-beta
Version:        %{app_version}
Release:        1
Summary:        Track wallets, budgets and debts in several currencies
License:        MIT
URL:            https://github.com/36chubm54/Ledgera
Vendor:         Ledgera
# The keys of the ledger live in the desktop's keyring through this program. By path: Fedora and
# openSUSE name its package differently.
Requires:       /usr/bin/secret-tool

# The bundled Java and Rust libraries are nobody else's business and stay as they were built.
%global __provides_exclude_from ^/opt/.*$
%global __os_install_post %{nil}
%global debug_package %{nil}
%global _build_id_links none
%global _binary_payload w19.zstdio

%description
Ledgera keeps your personal finances on your own computer: wallets, income
and expenses, budgets, debts, assets and goals, regular payments, analytics
and reports. No account is needed.

This is a beta version: keep a backup of your data.

%install
mkdir -p %{buildroot}
cp -a %{app_tree}/. %{buildroot}/

%files
%defattr(-,root,root,-)
/opt/ledgera-beta
/usr/share/applications/%{app_id}.desktop
/usr/share/icons/hicolor/*/apps/%{app_id}.png
/usr/share/metainfo/%{app_id}.metainfo.xml
