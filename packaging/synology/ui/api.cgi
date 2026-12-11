#!/bin/sh
# Hands the app's requests to the agent (see ncmanager cgi).
pkg=${SCRIPT_NAME#*/3rdparty/}
pkg=${pkg%%/*}
case "$pkg" in '' | *[!A-Za-z0-9_-]*) pkg=NCManager ;; esac
NCM_VAR="/var/packages/$pkg/var" exec "/var/packages/$pkg/target/bin/ncmanager" cgi
