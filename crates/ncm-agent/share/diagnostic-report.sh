#!/bin/bash
# nc-snapshot.sh - privacy-safe snapshot of a Synology DSM + Nextcloud setup.
#
# Runs on the NAS as root. All raw data is collected into a private RAM
# directory, anonymized by the embedded Python sanitizer and verified against
# every secret, domain, mail address and public IP seen in the raw data.
# Only if that check is clean, a tar.gz of the anonymized copy is written to
# stdout. Raw data never leaves the NAS and is deleted on exit.
# The script only reads; it changes nothing on the system.
#
# Usage: sudo ./nc-snapshot.sh > snapshot.tar.gz
#        sudo ./nc-snapshot.sh -t    (collect and check, list files, no tarball)

set -u
umask 077
PATH=/usr/syno/bin:/usr/syno/sbin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
LIST_ONLY=0
[ "${1:-}" = "-t" ] && LIST_ONLY=1

if [ "$(id -u)" != 0 ]; then echo "nc-snapshot: must run as root" >&2; exit 1; fi
if [ -t 1 ] && [ "$LIST_ONLY" = 0 ]; then echo "nc-snapshot: redirect stdout to a file" >&2; exit 1; fi
command -v python3 >/dev/null || { echo "nc-snapshot: python3 missing" >&2; exit 1; }

BASE=$(mktemp -d /dev/shm/ncsnap.XXXXXX 2>/dev/null || mktemp -d /tmp/ncsnap.XXXXXX)
trap 'rm -rf "$BASE"' EXIT INT TERM
RAW=$BASE/raw; CLEAN=$BASE/clean; CANARY=$BASE/canary
mkdir -p "$RAW" "$CLEAN" "$CANARY"
log() { echo "nc-snapshot: $*" >&2; }

# sh NAME 'command'  - store command output (stdout+stderr) as RAW/NAME
sh_() {
    local name=$1; shift
    mkdir -p "$RAW/$(dirname "$name")"
    timeout 180 bash -c "$1" >"$RAW/$name" 2>&1
    local rc=$?; [ $rc = 0 ] || echo "[exit $rc]" >>"$RAW/$name"
}
# cp_ SRC NAME  - copy a readable regular file (max 2 MiB), never key material
cp_() {
    local src=$1 name=$2
    case "$src" in *privkey*|*.key|*/id_rsa*|*/id_ed25519*|*/id_ecdsa*|*shadow*|*.p12|*.pfx) return 0;; esac
    [ -f "$src" ] && [ -r "$src" ] || return 0
    [ "$(stat -c %s "$src")" -le 2097152 ] || return 0
    mkdir -p "$RAW/$(dirname "$name")"
    cat "$src" >"$RAW/$name"
}
# api NAME API METHOD VERSION [extra args]  - local DSM Web API call as system admin
api() {
    local name=$1 a=$2 m=$3 v=$4; shift 4
    sh_ "dsm-api/$name.json" "synowebapi --exec api=$a method=$m version=$v $* 2>/dev/null | sed '/^\[Line [0-9]*\]/d'"
}

NC_RELATED='nextcloud|mariadb|mysql|postgres|redis|valkey|keydb|collabora|onlyoffice|imaginary|notify|clamav|elastic|whiteboard|talk|coturn|spreed|harp|appapi|nginx|proxy|traefik|caddy|swag|bridge|cron|socket'
log "collecting DSM data"
# Name of the NAS (used as an extra canary, never written to the output)
{ hostname; cat /etc/hostname 2>/dev/null; sed -n 's/^hostname="\{0,1\}\([^"]*\)"\{0,1\}$/\1/p' /etc/synoinfo.conf; } >"$CANARY/hostnames" 2>/dev/null

cp_ /etc.defaults/VERSION dsm/VERSION
cp_ /etc/synoinfo.conf dsm/synoinfo.conf
sh_ dsm/uname 'uname -srmv'
sh_ dsm/packages 'synopkg list'
sh_ dsm/hardware 'nproc; free -m; grep -m1 "model name" /proc/cpuinfo; cat /proc/mdstat; df -hT | grep -E "^Filesystem|/volume"'
sh_ dsm/mounts 'mount | grep -E " /volume[0-9]+ "'
sh_ dsm/network 'ip -o addr; echo; ip route; echo; cat /etc/resolv.conf'
sh_ dsm/time 'readlink /etc/localtime; cat /etc/TZ 2>/dev/null; date -R'
cp_ /etc/crontab dsm/crontab
sh_ dsm/scheduled-tasks 'synoschedtask --get'
for f in /usr/syno/etc/synoschedule.d/*/*.task; do cp_ "$f" "dsm/synoschedule.d/$(basename "$(dirname "$f")")-$(basename "$f")"; done
sh_ dsm/php-fpm-processes 'ps -eo user,args | grep -E "php[0-9]+-fpm|httpd|redis|mysqld|mariadbd" | grep -v grep | sed "s/ \+/ /g" | sort | uniq -c'
for y in $(ps -eo args | sed -n 's/.*php[0-9]*-fpm.* -y \([^ ]*\).*/\1/p' | sort -u); do
    cp_ "$y" "php-fpm$y"
    for inc in $(sed -n 's/^[[:space:]]*include[[:space:]]*=[[:space:]]*//p' "$y" 2>/dev/null); do
        for f in $inc; do cp_ "$f" "php-fpm$f"; done
    done
done
sh_ dsm/task-scheduler 'sqlite3 -header /usr/syno/etc/esynoscheduler/esynoscheduler.db "select * from task"'
sh_ dsm/shares 'synoshare --enum ALL'
sh_ dsm/users-groups 'synogroup --get administrators | grep -c "^[0-9]*:\[" ; synouser --enum local | head -1; synogroup --enum local | head -1'
sh_ dsm/ssh-config 'grep -vE "^\s*(#|$)" /etc/ssh/sshd_config'
# Kernel settings: files and the values that matter for Redis, MariaDB and many connections
cp_ /etc/sysctl.conf dsm/sysctl.conf
cp_ /etc.defaults/sysctl.conf dsm/sysctl.defaults.conf
for f in /etc/sysctl.d/*.conf /usr/lib/sysctl.d/*.conf /run/sysctl.d/*.conf; do cp_ "$f" "dsm/sysctl.d/$(basename "$f")"; done
sh_ dsm/sysctl-values 'for k in vm.overcommit_memory vm.overcommit_ratio vm.swappiness vm.vfs_cache_pressure vm.dirty_ratio vm.dirty_background_ratio vm.max_map_count net.core.somaxconn net.core.netdev_max_backlog net.ipv4.tcp_max_syn_backlog net.ipv4.ip_local_port_range net.ipv4.tcp_fin_timeout net.ipv4.tcp_tw_reuse fs.file-max fs.inotify.max_user_watches fs.inotify.max_user_instances; do printf "%s = %s\n" "$k" "$(sysctl -n "$k" 2>/dev/null)"; done; echo "transparent_hugepage = $(cat /sys/kernel/mm/transparent_hugepage/enabled 2>/dev/null)"; echo "ulimit -n (root) = $(ulimit -n)"'
# Web server tweaks outside Web Station (timeouts, HSTS)
for f in /etc/nginx/conf.d/*.conf /usr/local/etc/nginx/conf.d/*.conf; do cp_ "$f" "nginx-custom$f"; done
sh_ webstation/mustache-timeouts 'grep -n "proxy_read_timeout\|proxy_send_timeout\|proxy_connect_timeout\|client_max_body_size" /var/packages/WebStation/target/misc/*.mustache 2>/dev/null'
# PHP: Web Station profile directories and the package extension lists
for f in /var/packages/WebStation/etc/php_profile/*/conf.d/*.ini /var/packages/WebStation/etc/php_profile/*/fpm.d/*.conf /var/packages/WebStation/etc/php_profile/*/*.ini /var/packages/WebStation/etc/php_profile/*/*.conf; do cp_ "$f" "webstation$f"; done
for f in /volume*/@appstore/PHP*/misc/extension_list.json /volume*/@appstore/PHP*/misc/php-fpm.ini; do cp_ "$f" "php-package$f"; done
sh_ dsm/services 'synosystemctl list-units --type=service 2>/dev/null | grep -iE "nginx|php|maria|redis|docker|container|pkg-" || systemctl list-units --type=service --no-pager | grep -iE "nginx|php|maria|redis|docker|pkg-"'

api web-dsm            SYNO.Core.Web.DSM get 2
api web-dsm-external   SYNO.Core.Web.DSM.External get 2
api tls-profile        SYNO.Core.Web.Security.TLSProfile get 1
api http-compression   SYNO.Core.Web.Security.HTTPCompression get 1
api reverse-proxy      SYNO.Core.AppPortal.ReverseProxy list 1
api access-control     SYNO.Core.AppPortal.AccessControl list 1
api certificates       SYNO.Core.Certificate.CRT list 1
api cert-services      SYNO.Core.Certificate.Service get 1
api firewall           SYNO.Core.Security.Firewall get 1
api firewall-profiles  SYNO.Core.Security.Firewall.Profile list 1
api firewall-rules     SYNO.Core.Security.Firewall.Rules get 1 'name=\"default\"'
api autoblock          SYNO.Core.Security.AutoBlock get 1
api dos-protection     SYNO.Core.Security.DoS get 2
api security-dsm       SYNO.Core.Security.DSM get 4
api terminal           SYNO.Core.Terminal get 3
api ddns               SYNO.Core.DDNS.Record list 1
api quickconnect       SYNO.Core.QuickConnect get 2
api network            SYNO.Core.Network get 2
api network-ifaces     SYNO.Core.Network.Interface list 1
api proxy              SYNO.Core.Network.Proxy get 1
api ntp                SYNO.Core.Region.NTP get 2
api mail-notification  SYNO.Core.Notification.Mail.Conf get 1
api upgrade-setting    SYNO.Core.Upgrade.Setting get 4
api shares             SYNO.Core.Share list 1 'additional=[\"encryption\",\"hidden\",\"recyclebin\",\"enable_share_compress\",\"enable_share_cow\",\"share_quota\"]'
api user-home          SYNO.Core.User.Home get 1
api smb                SYNO.Core.FileServ.SMB get 3
api nfs                SYNO.Core.FileServ.NFS get 2
api packages           SYNO.Core.Package list 2 'additional=[\"status\",\"startable\"]'
api hibernation        SYNO.Core.Hardware.Hibernation get 1
api power-schedule     SYNO.Core.Hardware.PowerSchedule load 1
api snmp               SYNO.Core.SNMP get 1
api docker-projects    SYNO.Docker.Project list 1
api docker-registry    SYNO.Docker.Registry get 1
api webstation-status  SYNO.WebStation.Status get 1
api webstation-default SYNO.WebStation.Default get 1
api webstation-php     SYNO.WebStation.PHP.Profile list 1
api webstation-portals SYNO.WebStation.WebService.Portal list 1
api webstation-svcs    SYNO.WebStation.WebService.Service list 1
api webstation-backend SYNO.WebStation.HTTP.VHost list 1

# Certificates: metadata only (subject, issuer, validity, SANs), never keys
sh_ dsm/certificate-details 'for c in /usr/syno/etc/certificate/_archive/*/cert.pem; do [ -f "$c" ] || continue; echo "== $(basename "$(dirname "$c")")"; openssl x509 -in "$c" -noout -subject -issuer -dates -ext subjectAltName 2>/dev/null; done'
cp_ /usr/syno/etc/certificate/_archive/INFO dsm/certificate-INFO.json

# Web server configuration (reverse proxy, Web Station vhosts)
for f in /etc/nginx/sites-enabled/* /usr/local/etc/nginx/sites-enabled/* /usr/local/etc/nginx/conf.d/*/* /usr/local/etc/nginx/conf.d/*.conf; do
    [ -f "$f" ] && cp_ "$f" "nginx${f}"
done
cp_ /usr/syno/etc/www/ReverseProxy.json dsm/ReverseProxy.json
for f in /var/packages/WebStation/etc/*.json /usr/syno/etc/packages/WebStation/*.json; do cp_ "$f" "webstation/$(basename "$f")"; done
for f in /usr/local/etc/php*/cli/php.ini /usr/local/etc/php*/cli/conf.d/*.ini /usr/local/etc/php*/conf.d/*.ini /usr/local/etc/php*/fpm.d/*.conf /usr/local/etc/php*/conf.d/*.conf; do
    [ -f "$f" ] && cp_ "$f" "php${f}"
done
for f in /var/packages/MariaDB10/etc/my.cnf /var/packages/MariaDB10/etc/*.cnf /var/packages/MariaDB10/target/etc/my.cnf; do cp_ "$f" "mariadb10/$(basename "$f")"; done
for f in /usr/local/etc/apache24/sites-enabled*/* /usr/local/etc/apache24/conf.d/* /usr/local/etc/apache24/conf/extra/httpd-*.conf; do
    [ -f "$f" ] && cp_ "$f" "apache${f}"
done
for f in /var/packages/redis/target/etc/redis.conf /var/packages/redis/var/redis.conf /var/packages/Redis/etc/redis.conf; do cp_ "$f" "redis/$(basename "$(dirname "$f")")-redis.conf"; done
sh_ dsm/php-binaries 'ls -1 /usr/local/bin/php* 2>/dev/null; for p in /usr/local/bin/php[0-9]*; do [ -x "$p" ] && echo "$p: $($p -v 2>/dev/null | head -1)"; done'

# Container Manager / Docker
if command -v docker >/dev/null && docker info >/dev/null 2>&1; then
    log "collecting Docker data"
    sh_ docker/version 'docker version'
    sh_ docker/info 'docker info'
    sh_ docker/ps 'docker ps -a --no-trunc --format "{{.Names}}\t{{.Image}}\t{{.Status}}\t{{.Ports}}"'
    sh_ docker/images 'docker images --format "{{.Repository}}:{{.Tag}}\t{{.CreatedSince}}\t{{.Size}}"'
    sh_ docker/networks 'docker network ls; for n in $(docker network ls -q); do docker network inspect "$n"; done'
    sh_ docker/volumes 'docker volume ls'
    # only containers that can belong to a Nextcloud setup
    for c in $(docker ps -a --format '{{.Names}} {{.Image}}' | awk -v re="$NC_RELATED" 'tolower($0) ~ re {print $1}'); do
        sh_ "docker/inspect/$c.json" "docker inspect '$c'"
    done
    # Compose files, env files and bind-mounted config files of those containers
    for c in $(docker ps -a --format '{{.Names}} {{.Image}}' | awk -v re="$NC_RELATED" 'tolower($0) ~ re {print $1}'); do
        wd=$(docker inspect -f '{{ index .Config.Labels "com.docker.compose.project.working_dir" }}' "$c" 2>/dev/null)
        for f in $(docker inspect -f '{{ index .Config.Labels "com.docker.compose.project.config_files" }}' "$c" 2>/dev/null | tr ',' ' ') "$wd/.env"; do
            cp_ "$f" "compose$f"
        done
        docker inspect -f '{{range .Mounts}}{{.Source}}{{"\n"}}{{end}}' "$c" 2>/dev/null | while read -r m; do
            [ -n "$m" ] || continue
            if [ -f "$m" ]; then
                case "$m" in *.cnf|*.conf|*.sh|*.ini|*.yml|*.yaml|*.json) cp_ "$m" "mounts$m";; esac
            elif [ -d "$m" ]; then
                for f in "$m"/*.conf "$m"/*.cnf "$m"/conf.d/*.cnf "$m"/*.sh; do cp_ "$f" "mounts$f"; done
            fi
        done
    done
    # Compose projects and env files below the docker shares (not container file systems)
    find /volume*/docker -maxdepth 3 -type f \( -name '*compose*.y*ml' -o -name '.env' -o -name '*.env' -o -name 'Dockerfile' \) \
        -not -path '*/@eaDir/*' -size -512k 2>/dev/null | awk -v re="$NC_RELATED" 'tolower($0) ~ re' | while read -r f; do cp_ "$f" "compose${f}"; done
fi

# Nextcloud inside containers
nc_container_occ() {
    local c=$1 occ user
    for occ in /var/www/html/occ /app/www/public/occ /config/www/nextcloud/occ /var/www/nextcloud/occ; do
        docker exec "$c" test -f "$occ" 2>/dev/null || continue
        user=$(docker exec "$c" stat -c %U "$(dirname "$occ")/config/config.php" 2>/dev/null || echo www-data)
        echo "$occ $user"; return 0
    done
    return 1
}
if command -v docker >/dev/null && docker info >/dev/null 2>&1; then
    for c in $(docker ps --format '{{.Names}}'); do
        r=$(nc_container_occ "$c") || continue
        occ=${r% *}; u=${r#* }; d=nextcloud/container-$c
        log "collecting Nextcloud data from container $c"
        o="docker exec -u $u $c php $occ"
        sh_ "$d/occ-status.json"       "$o status --output=json"
        sh_ "$d/occ-app-list.json"     "$o app:list --output=json"
        sh_ "$d/occ-config-list.json"  "$o config:list"
        sh_ "$d/occ-setupchecks.json"  "$o setupchecks --output=json"
        sh_ "$d/occ-background-mode"   "$o config:app:get core backgroundjobs_mode; $o config:app:get core lastcron"
        sh_ "$d/occ-encryption"        "$o encryption:status"
        sh_ "$d/occ-user-count"        "$o user:report"
        sh_ "$d/php-version"           "docker exec $c php -v"
        sh_ "$d/php-modules"           "docker exec $c php -m"
        sh_ "$d/php-ini-values"        "docker exec $c php -r 'foreach ([\"memory_limit\",\"upload_max_filesize\",\"post_max_size\",\"max_execution_time\",\"max_input_time\",\"output_buffering\",\"date.timezone\",\"opcache.enable\",\"opcache.memory_consumption\",\"opcache.interned_strings_buffer\",\"opcache.max_accelerated_files\",\"opcache.revalidate_freq\",\"opcache.jit\",\"opcache.jit_buffer_size\",\"apc.enable_cli\",\"apc.shm_size\",\"session.save_handler\",\"redis.session.locking_enabled\"] as \$k) echo \$k, \" = \", var_export(ini_get(\$k), true), PHP_EOL;'"
        sh_ "$d/php-ini-files"         "docker exec $c sh -c 'php --ini; for f in /usr/local/etc/php/conf.d/*.ini /usr/local/etc/php-fpm.d/*.conf; do echo \"== \$f\"; grep -vE \"^\s*(;|\$)\" \"\$f\"; done'"
        sh_ "$d/webserver-config"      "docker exec $c sh -c 'for f in /etc/apache2/sites-enabled/*.conf /etc/apache2/conf-enabled/*.conf /etc/nginx/nginx.conf /etc/nginx/conf.d/*.conf; do [ -f \"\$f\" ] && echo \"== \$f\" && grep -vE \"^\s*(#|\$)\" \"\$f\"; done'"
        sh_ "$d/crontab"               "docker exec $c sh -c 'crontab -l -u $u 2>/dev/null; cat /var/spool/cron/crontabs/* 2>/dev/null'"
        sh_ "$d/htaccess-diff"         "docker exec $c sh -c 'cd $(dirname "$occ") && sed -n \"/#### DO NOT CHANGE ANYTHING ABOVE THIS LINE ####/,\\\$p\" .htaccess; cat .user.ini 2>/dev/null'"
        sh_ "$d/data-dir"              "docker exec $c sh -c 'df -h \$(php -r \"include \\\"$(dirname "$occ")/config/config.php\\\"; echo \\\$CONFIG[\\\"datadirectory\\\"];\") | tail -1'"
    done
    # Database and cache containers: server variables (passwords stay inside the container)
    for c in $(docker ps --format '{{.Names}} {{.Image}}' | awk 'tolower($2) ~ /mariadb|mysql/ {print $1}'); do
        sh_ "db/container-$c-variables" "docker exec $c sh -c 'P=\${MYSQL_ROOT_PASSWORD:-\$MARIADB_ROOT_PASSWORD}; C=\$(command -v mariadb || command -v mysql); \$C -uroot -p\"\$P\" -N -e \"SELECT VERSION(); SHOW GLOBAL VARIABLES\" 2>&1'"
        sh_ "db/container-$c-status" "docker exec $c sh -c 'P=\${MYSQL_ROOT_PASSWORD:-\$MARIADB_ROOT_PASSWORD}; C=\$(command -v mariadb || command -v mysql); \$C -uroot -p\"\$P\" -N -e \"SHOW GLOBAL STATUS\" 2>&1'"
    done
    for c in $(docker ps --format '{{.Names}} {{.Image}}' | awk 'tolower($2) ~ /postgres/ {print $1}'); do
        sh_ "db/container-$c-settings" "docker exec $c sh -c 'psql -U \"\${POSTGRES_USER:-postgres}\" -At -c \"SELECT version()\" -c \"SELECT name, setting FROM pg_settings WHERE source <> '\''default'\''\"'"
    done
    for c in $(docker ps --format '{{.Names}} {{.Image}}' | awk 'tolower($2) ~ /redis|valkey|keydb/ {print $1}'); do
        P=$(docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' "$c" | sed -n 's/^REDIS_\(HOST_\)\{0,1\}PASSWORD=//p' | head -1)
        [ -n "$P" ] || P=$(docker inspect -f '{{range .Args}}{{println .}}{{end}}' "$c" | grep -A1 -x -- --requirepass | tail -n +2)
        [ -n "$P" ] || P=$(docker exec "$c" sh -c 'cat /usr/local/etc/redis/*.conf /etc/redis/*.conf 2>/dev/null' | sed -n 's/^requirepass[[:space:]]*//p' | tr -d '"' | head -1)
        export REDISCLI_AUTH="$P"
        sh_ "cache/container-$c-config" "docker exec -e REDISCLI_AUTH $c sh -c 'C=\$(command -v redis-cli || command -v valkey-cli); S=\$(ls /tmp/redis/*.sock /run/redis/*.sock /var/run/redis/*.sock /tmp/*.sock 2>/dev/null | head -1); \$C \${S:+-s \$S} --no-auth-warning CONFIG GET \"*\"' 2>&1 | paste - -"
        sh_ "cache/container-$c-info" "docker exec -e REDISCLI_AUTH $c sh -c 'C=\$(command -v redis-cli || command -v valkey-cli); S=\$(ls /tmp/redis/*.sock /run/redis/*.sock /var/run/redis/*.sock /tmp/*.sock 2>/dev/null | head -1); \$C \${S:+-s \$S} --no-auth-warning INFO' 2>&1"
        unset REDISCLI_AUTH P
    done
fi

# Owner/mode overview of a Nextcloud webroot and its data directory (no file contents)
nc_perm_report() {
    local root=$1 u=$2 php=$3 data
    data=$(sudo -u "$u" "$php" -r "include '$root/config/config.php'; echo \$CONFIG['datadirectory'];" 2>/dev/null)
    for p in "$root" "$root/apps" "$root/config" "$root/config/config.php" "$root/themes" "$root/updater" "$root/occ" "$root/.htaccess" "$root/.user.ini" "$data" "$data/.ocdata" "$data/nextcloud.log"; do
        [ -e "$p" ] && echo "$(stat -c '%U:%G %a' "$p")  ${p#$root}"
    done
    echo "== webroot files (owner group mode count)"
    find "$root" -xdev -type f -printf '%u:%g %m\n' 2>/dev/null | sort | uniq -c | sort -rn | head -8
    echo "== webroot dirs"
    find "$root" -xdev -type d -printf '%u:%g %m\n' 2>/dev/null | sort | uniq -c | sort -rn | head -8
    echo "== data dir, top two levels"
    [ -n "$data" ] && find "$data" -maxdepth 2 -printf '%y %u:%g %m\n' 2>/dev/null | sort | uniq -c | sort -rn | head -8
    echo "== ACLs"
    for p in "$root" "$root/config" "$data"; do
        [ -e "$p" ] && echo "-- ${p#$root}" && synoacltool -get "$p" 2>&1 | grep -vE '^\s*$' | head -12
    done
}
export -f nc_perm_report 2>/dev/null

# Helper: ask every running PHP-FPM pool for its effective configuration (phpinfo + JSON)
HELP=$BASE/helpers; mkdir -p "$HELP"
cat >"$HELP/fcgi.py" <<'FCGIEOF'
import socket, struct, sys
def rec(t, rid, content):
    return struct.pack('!BBHHBx', 1, t, rid, len(content), 0) + content
def nv(k, v):
    k, v = k.encode(), v.encode()
    def ln(x): return struct.pack('!B', len(x)) if len(x) < 128 else struct.pack('!I', len(x) | 0x80000000)
    return ln(k) + ln(v) + k + v
sock_path, script = sys.argv[1], sys.argv[2]
params = {'SCRIPT_FILENAME': script, 'SCRIPT_NAME': '/' + script.rsplit('/', 1)[-1], 'REQUEST_METHOD': 'GET',
          'QUERY_STRING': '', 'REQUEST_URI': '/', 'DOCUMENT_ROOT': script.rsplit('/', 1)[0], 'SERVER_PROTOCOL': 'HTTP/1.1',
          'GATEWAY_INTERFACE': 'CGI/1.1', 'SERVER_SOFTWARE': 'nc-snapshot', 'REMOTE_ADDR': '127.0.0.1', 'CONTENT_LENGTH': '0'}
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); s.settimeout(60); s.connect(sock_path)
body = b''.join(nv(k, v) for k, v in params.items())
s.sendall(rec(1, 1, struct.pack('!HB5x', 1, 0)) + rec(4, 1, body) + rec(4, 1, b'') + rec(5, 1, b''))
out = b''; buf = b''
while True:
    d = s.recv(65536)
    if not d: break
    buf += d
    while len(buf) >= 8:
        _, t, _, l, pad = struct.unpack('!BBHHB', buf[:7]); total = 8 + l + pad
        if len(buf) < total: break
        if t in (6, 7): out += buf[8:8 + l]
        buf = buf[total:]
sys.stdout.write(out.decode('utf-8', 'replace').split('\r\n\r\n', 1)[-1])
FCGIEOF
cat >"$HELP/probe.php" <<'PHPEOF'
<?php
header('Content-Type: text/plain');
$r = ['version' => PHP_VERSION, 'sapi' => PHP_SAPI, 'loaded_ini' => php_ini_loaded_file(), 'scanned_ini' => php_ini_scanned_files(),
      'extensions' => get_loaded_extensions(), 'zend_extensions' => get_loaded_extensions(true), 'temp_dir' => sys_get_temp_dir(),
      'ini' => ini_get_all(null, false)];
if (function_exists('opcache_get_status')) { $o = @opcache_get_status(false); if ($o) { unset($o['scripts']); } $r['opcache'] = $o; }
if (function_exists('apcu_sma_info')) { $r['apcu_sma'] = @apcu_sma_info(true); $c = @apcu_cache_info(true); $r['apcu_cache'] = $c; }
$r['realpath_cache_size_used'] = realpath_cache_size();
echo json_encode($r, JSON_PRETTY_PRINT | JSON_PARTIAL_OUTPUT_ON_ERROR), "\n==== phpinfo ====\n";
ob_start(); phpinfo(INFO_GENERAL | INFO_CONFIGURATION | INFO_MODULES); $h = ob_get_clean();
echo html_entity_decode(strip_tags(preg_replace('#</t[dh]>#', "\t", preg_replace('#</tr>|<br ?/?>|</h[12]>#', "\n", $h))));
PHPEOF
cat >"$HELP/logagg.py" <<'LOGEOF'
import json, re, sys, collections, os
# Aggregates a log into counts of normalized message patterns.
# Everything that can identify hosts, people or files is masked BEFORE any
# truncation, and truncation never cuts inside a word.
path, kind = sys.argv[1], sys.argv[2]
size = os.path.getsize(path)
with open(path, 'rb') as f:
    f.seek(max(0, size - 64 * 1024 * 1024))
    data = f.read().decode('utf-8', 'replace').splitlines()
MASKS = [
    (re.compile(r'[\w.%+-]+@[\w-]+(\.[\w-]+)+'), '<mail>'),
    (re.compile(r'\b[a-z][a-z0-9+.-]*://\S+', re.I), '<url>'),
    (re.compile(r'(?<![\w:])(?=[0-9a-f:]*:[0-9a-f]*:)[0-9a-f:]{2,39}(?![\w:])', re.I), '<ip>'),
    (re.compile(r'\b\d{1,3}(\.\d{1,3}){3}\b'), '<ip>'),
    (re.compile(r'\b[\w-]+(\.[\w-]+)+\.?\b'), '<host>'),
    (re.compile(r'(/[^\s:,;)"\']+)+'), '/…'),
    (re.compile(r'(Login failed:|user|User|for)\s+[^\s(]+', re.I), r'\1 <user>'),
    (re.compile(r'\b[0-9a-f]{8,}\b', re.I), '#'),
    (re.compile(r'\d+'), 'N'),
]
def norm(m, limit=160):
    for rx, rep in MASKS:
        m = rx.sub(rep, m)
    m = re.sub(r'\s+', ' ', m).strip()
    if len(m) > limit:
        m = m[:limit].rsplit(' ', 1)[0] + ' …'
    return m
names = {0: 'DEBUG', 1: 'INFO', 2: 'WARN', 3: 'ERROR', 4: 'FATAL'}
lv = collections.Counter(); apps = collections.Counter(); msgs = collections.Counter(); exc = collections.Counter()
first = last = None; n = bad = 0
for line in data:
    if kind == 'nextcloud':
        try:
            e = json.loads(line)
        except ValueError:
            bad += 1; continue
        n += 1; t = e.get('time'); first = first or t; last = t
        level = names.get(e.get('level'), str(e.get('level')))
        lv[level] += 1; apps[(level, e.get('app'))] += 1
        msgs[(level, e.get('app'), norm(str(e.get('message', ''))))] += 1
        ex = e.get('exception')
        if isinstance(ex, dict):
            exc[str(ex.get('Exception', '?'))] += 1
    else:
        n += 1
        parts = line.split(';', 4)
        if len(parts) == 5 and parts[3] in ('emerg', 'alert', 'crit', 'error', 'warn', 'notice', 'info', 'debug'):
            level, msg = parts[3], parts[4]                      # Web Station Apache format
        else:
            m = re.search(r'\[(?:[a-z_]+:)?(emerg|alert|crit|error|warn|notice|info|debug)\]', line)
            level = m.group(1) if m else '?'
            msg = re.sub(r'^.*?\[(?:[a-z_]+:)?(?:emerg|alert|crit|error|warn|notice|info|debug)\]\s*(\d+#\d+:\s*\*?\d*\s*)?', '', line)
            msg = re.sub(r',\s*(client|server|request|upstream|host|referrer):.*$', '', msg)   # nginx context fields
        lv[level] += 1
        msgs[(level, '', norm(msg))] += 1
print('file size: %d bytes, parsed entries: %d, unparsable lines: %d, first: %s, last: %s' % (size, n, bad, first, last))
print('== by level'); [print('%7d %s' % (c, k)) for k, c in lv.most_common()]
if apps:
    print('== by level/app'); [print('%7d %s %s' % (c, k[0], k[1])) for k, c in apps.most_common(25)]
if exc:
    print('== exceptions'); [print('%7d %s' % (c, k)) for k, c in exc.most_common(20)]
print('== top messages (normalized)'); [print('%7d %s %s %s' % (c, k[0], k[1], k[2])) for k, c in msgs.most_common(40)]
LOGEOF
fpm_probe() {
    local out=$1 tmpdir=/var/services/tmp f sock
    [ -d "$tmpdir" ] || tmpdir=/tmp
    f=$(mktemp "$tmpdir/ncsnap-XXXXXX.php"); cat "$HELP/probe.php" >"$f"; chmod 644 "$f"
    for sock in /run/php-fpm/*.sock; do
        [ -S "$sock" ] || continue
        sh_ "$out/$(basename "$sock" .sock)" "python3 -I $HELP/fcgi.py $sock $f"
    done
    rm -f "$f"
}
fpm_probe php-fpm-runtime

# Native Nextcloud (Web Station)
for cfg in $(find /volume*/web /var/services/web -maxdepth 4 -path '*/config/config.php' 2>/dev/null | sort -u); do
    root=$(dirname "$(dirname "$cfg")"); [ -f "$root/occ" ] || continue
    u=$(stat -c %U "$cfg"); php=$(ls -1 /usr/local/bin/php[0-9][0-9] 2>/dev/null | sort -V | tail -1)
    d=nextcloud/native-$(basename "$root")
    log "collecting Nextcloud data from $root"
    o="sudo -u $u $php $root/occ"
    sh_ "$d/php-binary"            "echo $php; $php -v"
    sh_ "$d/occ-status.json"       "$o status --output=json"
    sh_ "$d/occ-app-list.json"     "$o app:list --output=json"
    sh_ "$d/occ-config-list.json"  "$o config:list"
    sh_ "$d/occ-setupchecks.json"  "$o setupchecks --output=json"
    sh_ "$d/htaccess-diff"         "sed -n '/#### DO NOT CHANGE ANYTHING ABOVE THIS LINE ####/,\$p' $root/.htaccess; cat $root/.user.ini 2>/dev/null"
    sh_ "$d/occ-background-mode"   "$o config:app:get core backgroundjobs_mode; $o config:app:get core lastcron"
    sh_ "$d/occ-encryption"        "$o encryption:status"
    sh_ "$d/occ-user-count"        "$o user:report"
    sh_ "$d/php-modules"           "$php -m"
    sh_ "$d/permissions"           "nc_perm_report $root $u $php"
    sh_ "$d/integrity-core"        "$o integrity:check-core --output=json"
    sh_ "$d/eadir-in-webroot"      "find $root -name @eaDir -type d 2>/dev/null | wc -l"
    sh_ "$d/occ-commands"          "$o list --raw | cut -d' ' -f1"
    $o list --raw 2>/dev/null | grep -q '^system:show ' && sh_ "$d/occ-system-show" "$o system:show"
    sh_ "$d/occ-db-info"           "$o db:info"
    sh_ "$d/occ-db-size"           "$o db:size"
    sh_ "$d/occ-db-index-usage"    "$o db:index-usage"
    sh_ "$d/occ-db-schema-check"   "$o db:schema:check"
    sh_ "$d/occ-db-locks"          "$o db:locks"
    sh_ "$d/occ-db-missing-indices" "$o db:add-missing-indices --dry-run"
    sh_ "$d/occ-db-missing-columns" "$o db:add-missing-columns --dry-run"
    sh_ "$d/occ-db-missing-pkeys"  "$o db:add-missing-primary-keys --dry-run"
    sh_ "$d/occ-log-manage"        "$o log:manage"
    sh_ "$d/occ-log-file"          "$o log:file"
    sh_ "$d/occ-background-running" "$o background-job:running"
    lf=$(sudo -u $u $php -r "include '$root/config/config.php'; echo \$CONFIG['logfile'] ?? (\$CONFIG['datadirectory'] . '/nextcloud.log');" 2>/dev/null)
    [ -f "$lf" ] && sh_ "$d/log-nextcloud-summary" "python3 -I $HELP/logagg.py '$lf' nextcloud; ls -la $(dirname "$lf") | grep -c nextcloud.log"
    for wl in /var/packages/WebStation/var/log/apache24_error_log /var/packages/WebStation/var/log/nginx_error_log /var/log/nginx/error.log; do
        [ -f "$wl" ] && sh_ "$d/log-$(basename "$wl")-summary" "python3 -I $HELP/logagg.py '$wl' web"
    done
    sh_ "$d/data-dir"              "df -hT \$(sudo -u $u $php -r 'include \"$root/config/config.php\"; echo \$CONFIG[\"datadirectory\"];') | tail -1"
done

log "anonymizing"
SAN=$BASE/sanitize.py
cat >"$SAN" <<'PYEOF'
import ipaddress, json, os, re, sys

RAW, CLEAN, CANARY = sys.argv[1:4]

# ---- classification ----------------------------------------------------------
SENS_KEY = re.compile(
    r'(?i)(pass(word|wd|phrase)?|pwd|secret|token|salt|api_?key|access_?key|privkey|private_?key|'
    r'credential|authorization|(^|[_.\-])auth$|cookie|session_?id|instanceid|(^|[_.\-])serial(_?(number|no|num))?$|serialnumber|license_?key|dsn|'
    r'smtpname|nonce|server_alias|myds_account|quickconnect_?id|(^|[_.\-\[\'"])key[\'"\]]*$|_key$|hash$|bind_?dn|agent_?password)')
SAFE_VALUES = {'', 'true', 'false', 'null', 'none', 'yes', 'no', 'on', 'off', '0', '1',
               '***removed sensitive value***', '<redacted>', '[]', '{}', '""', "''", 'no value', 'n/a'}

def safe_value(v):
    s = v.strip().rstrip(',;').strip().strip('"\'').strip()
    low = s.lower()
    if s == '<REDACTED>' or s.startswith(('{', '[')):
        return True
    if re.fullmatch(r'v?\d+(\.\d+){1,3}', s):              # version numbers
        return True
    if low in SAFE_VALUES:
        return True
    if re.match(r'(/|\$[A-Za-z_{(]+[A-Za-z0-9_})]*/)', s) and ' ' not in s:   # file paths are not secrets
        return True
    if re.fullmatch(r'\$\{?[A-Za-z_][A-Za-z0-9_]*\}?', s):   # compose variable references
        return True
    if re.fullmatch(r'(?i)(sha256|sha512|bcrypt|argon2i?d?|md5|plain|login|oauth2?|none|ssl|tls|starttls)', s):
        return True
    return False

# key/value syntaxes; group 'v' is the value that gets replaced
KV = [
    re.compile(r'''^(?P<p>[ \t]*(?:-[ \t]+)?["']?)(?P<k>[A-Za-z0-9_.\-\[\]'$]{1,80})["']?[ \t]*(?:=>|:|=)[ \t]*(?P<v>[^\n]*?)[ \t]*$''', re.M),  # yaml/ini/php -i: value to end of line
    re.compile(r'''(['"])(?P<k>[^'"\n]{1,80})\1\s*=>\s*(['"])(?P<v>(?:\\.|(?!\3).)*?)\3'''),          # PHP array
    re.compile(r'''"(?P<k>[^"\n]{1,80})"\s*:\s*"(?P<v>(?:\\.|[^"\\])*)"'''),                         # JSON
    re.compile(r'''(?<![\w$])(?P<k>[A-Za-z_][A-Za-z0-9_.\-]{0,80})=(?P<q>["'])(?P<v>.*?)(?P=q)'''),    # KEY="v"
    re.compile(r'''(?<![\w$])(?P<k>[A-Za-z_][A-Za-z0-9_.\-]{0,80})=(?P<v>[^"'\s,;\]&]+)'''),           # KEY=v, --key=v
    re.compile(r'''--(?P<k>[A-Za-z0-9_\-]*(?:pass|secret|token|key)[A-Za-z0-9_\-]*)[ \t]+(?P<v>"[^"]*"|'[^']*'|[^\s-]\S*)''', re.I),
    re.compile(r'''(?P<k>(?:mysql|mysqldump|mariadb|mariadb-dump|mysqladmin)\b[^\n]*?\s-p)(?P<v>[^\s\-]\S*)'''),
    re.compile(r'''(?i)(?P<k>bearer|basic|identified by)[ \t]+(?P<v>'[^']*'|"[^"]*"|(?=[A-Za-z0-9._~+/=\-]*(?-i:[A-Z0-9]))[A-Za-z0-9._~+/=\-]{12,})'''),
    re.compile(r'''(?P<k>[a-z][a-z0-9+.\-]*://)(?P<v>[^/\s:@'"]+:[^/\s@'"]*)@'''),                      # URL userinfo
    re.compile(r'''(?i)(?P<k>requirepass|masterauth)\t(?P<v>\S+)'''),                                   # redis CONFIG GET
    re.compile(r'''^[ \t]*(?P<k>[A-Za-z0-9_.\-]*(?:pass|secret|token|key|auth)[A-Za-z0-9_.\-]*)[ \t]+(?P<v>[^\s#][^\n]*?)[ \t]*$''', re.M | re.I),  # "key value" config files
    re.compile(r'''^[ \t]*(?P<k>user[ \t]+\S+[^\n>#]*?)(?P<v>[>#]\S+)''', re.M),                        # redis ACL user lines
]
ALWAYS_SECRET_K = re.compile(r'(?i)^(bearer|basic|identified by|requirepass|masterauth|masteruser|.*://|.*\s-p|user\s.*)$')
PEM = re.compile(r'-----BEGIN [A-Z0-9 ]+-----.*?-----END [A-Z0-9 ]+-----', re.S)
TOKEN = re.compile(r'(?<![A-Za-z0-9+_/=\-.])(?=[A-Za-z0-9+_\-]*\d)(?=[A-Za-z0-9+_\-]*[A-Za-z])[A-Za-z0-9+_\-]{32,}={0,2}(?![A-Za-z0-9+_/=\-])')
EMAIL = re.compile(r'(?<![\w.+-])[A-Za-z0-9._%+\-]+@(?:[A-Za-z0-9\-]+\.)+[A-Za-z]{2,24}(?![\w-])')
DOMAIN = re.compile(r'(?<![\w@.\-])((?:[A-Za-z0-9](?:[A-Za-z0-9\-]{0,61}[A-Za-z0-9])?\.)+([A-Za-z]{2,24}))\.?(?![\w\-])')
IPV4 = re.compile(r'(?<![\d.])(?:\d{1,3}\.){3}\d{1,3}(?![\d.])')
IPV6 = re.compile(r'(?<![\w:])(?=[0-9A-Fa-f:]*:[0-9A-Fa-f]*:)[0-9A-Fa-f:]{6,39}(?![\w:])')
MAC = re.compile(r'(?<![\w:-])(?:[0-9A-Fa-f]{2}[:-]){5}[0-9A-Fa-f]{2}(?![\w:-])')

# all ASCII top-level domains of the public suffix list
GTLD = set('''aaa aarp abb abbott abbvie abc able abogado abudhabi ac academy accenture accountant accountants aco actor ad
ads adult ae aeg aero aetna af afl africa ag agakhan agency ai aig airbus airforce airtel akdn al alibaba
alipay allfinanz allstate ally alsace alstom am amazon americanexpress americanfamily amex amfam amica
amsterdam analytics android anquan anz ao aol apartments app apple aq aquarelle ar arab aramco archi army arpa
art arte as asda asia associates at athleta attorney au auction audi audible audio auspost author auto autos
avianca aw aws ax axa az azure ba baby baidu banamex bananarepublic band bank bar barcelona barclaycard
barclays barefoot bargains baseball basketball bauhaus bayern bb bbc bbt bbva bcg bcn bd be beats beauty beer
bentley berlin best bestbuy bet bf bg bh bharti bi bible bid bike bing bingo bio biz bj black blackfriday
blockbuster blog bloomberg blue bm bms bmw bn bnpparibas bo boats boehringer bofa bom bond boo book booking
bosch bostik boston bot boutique box br bradesco bridgestone broadway broker brother brussels bs bt build
builders business buy buzz bv bw by bz bzh ca cab cafe cal call calvinklein cam camera camp canon capetown
capital capitalone car caravan cards care career careers cars casa case cash casino cat catering catholic cba
cbn cbre cbs cc cd center ceo cern cf cfa cfd cg ch chanel channel charity chase chat cheap chintai christmas
chrome church ci cipriani circle cisco citadel citi citic city cityeats ck cl claims cleaning click clinic
clinique clothing cloud club clubmed cm cn co coach codes coffee college cologne com comcast commbank
community company compare computer comsec condos construction consulting contact contractors cooking cool coop
corsica country coupon coupons courses cpa cr credit creditcard creditunion cricket crown crs cruise cruises
cu cuisinella cv cw cx cy cymru cyou cz dabur dad dance data date dating datsun day dclk dds de deal dealer
deals degree delivery dell deloitte delta democrat dental dentist desi design dev dhl diamonds diet digital
direct directory discount discover dish diy dj dk dm dnp do docs doctor dog domains dot download drive dtv
dubai dunlop dupont durban dvag dvr dz earth eat ec eco edeka edu education ee eg email emerck energy engineer
engineering enterprises epson equipment er ericsson erni es esq estate et etisalat eu eurovision eus events
exchange expert exposed express extraspace fage fail fairwinds faith family fan fans farm farmers fashion fast
fedex feedback ferrari ferrero fi fidelity fido film final finance financial fire firestone firmdale fish
fishing fit fitness fj fk flickr flights flir florist flowers fly fm fo foo food football ford forex forsale
forum foundation fox fr free fresenius frl frogans frontdoor frontier ftr fujitsu fun fund furniture futbol
fyi ga gal gallery gallo gallup game games gap garden gay gb gbiz gd gdn ge gea gent genting george gf gg ggee
gh gi gift gifts gives giving gl glass gle global globo gm gmail gmbh gmo gmx gn godaddy gold goldpoint golf
goo goodyear goog google gop got gov gp gq gr grainger graphics gratis green gripe grocery group gs gt gu
guardian gucci guge guide guitars guru gw gy hair hamburg hangout haus hbo hdfc hdfcbank health healthcare
help helsinki here hermes hiphop hisamitsu hitachi hiv hk hkt hm hn hockey holdings holiday homedepot
homegoods homes homesense honda horse hospital host hosting hot hotels hotmail house how hr hsbc ht hu hughes
hyatt hyundai ibm icbc ice icu id ie ieee ifm ikano il im imamat imdb immo immobilien in inc industries
infiniti info ing ink institute insurance insure int international intuit investments io ipiranga iq ir irish
is ismaili ist istanbul it itau itv jaguar java jcb je jeep jetzt jewelry jio jll jm jmp jnj jo jobs joburg
jot joy jp jpmorgan jprs juegos juniper kaufen kddi ke kerryhotels kerrylogistics kerryproperties kfh kg kh ki
kia kids kim kinder kindle kitchen kiwi km kn koeln komatsu kosher kp kpmg kpn kr krd kred kuokgroup kw ky
kyoto kz la lacaixa lamborghini lamer lancaster land landrover lanxess lasalle lat latino latrobe law lawyer
lb lc lds lease leclerc lefrak legal lego lexus lgbt li lidl life lifeinsurance lifestyle lighting like lilly
limited limo lincoln link lipsy live living lk llc llp loan loans locker locus lol london lotte lotto love lpl
lplfinancial lr ls lt ltd ltda lu lundbeck luxe luxury lv ly ma madrid maif maison makeup man management mango
map market marketing markets marriott marshalls mattel mba mc mckinsey md me med media meet melbourne meme
memorial men menu merckmsd mg mh miami microsoft mil mini mint mit mitsubishi mk ml mlb mls mm mma mn mo mobi
mobile moda moe moi mom monash money monster mormon mortgage moscow moto motorcycles mov movie mp mq mr ms msd
mt mtn mtr mu museum music mv mw mx my mz na nab nagoya name natura navy nba nc ne nec net netbank netflix
network neustar new news next nextdirect nexus nf nfl ng ngo nhk ni nico nike nikon ninja nissan nissay nl no
nokia norton now nowruz nowtv np nr nra nrw ntt nu nyc nz obi observer office okinawa olayan olayangroup
oldnavy ollo om omega one ong onion onl online ooo open oracle orange org organic origins osaka otsuka ott ovh
pa page panasonic paris pars partners parts party pay pccw pe pet pf pfizer pg ph pharmacy phd philips phone
photo photography photos physio pics pictet pictures pid pin ping pink pioneer pizza pk pl place play
playstation plumbing plus pm pn pnc pohl poker politie porn post pr pramerica praxi press prime pro prod
productions prof progressive promo properties property protection pru prudential ps pt pub pw pwc py qa qpon
quebec quest racing radio re read realestate realtor realty recipes red redstone redumbrella rehab reise
reisen reit reliance ren rent rentals repair report republican rest restaurant review reviews rexroth rich
richardli ricoh ril rio rip ro rocher rocks rodeo rogers room rs rsvp ru rugby ruhr run rw rwe ryukyu sa
saarland safe safety sakura sale salon samsclub samsung sandvik sandvikcoromant sanofi sap sarl sas save saxo
sb sbi sbs sc sca scb schaeffler schmidt scholarships school schule schwarz science scot sd se search seat
secure security seek select sener services seven sew sex sexy sfr sg sh shangrila sharp shaw shell shia
shiksha shoes shop shopping shouji show showtime si silk sina singles site sj sk ski skin sky skype sl sling
sm smart smile sn sncf so soccer social softbank software sohu solar solutions song sony soy spa space sport
spot sr srl ss st stada staples star statebank statefarm stc stcgroup stockholm storage store stream studio
study style su sucks supplies supply support surf surgery suzuki sv swatch swiss sx sy sydney systems sz tab
taipei talk taobao target tatamotors tatar tattoo tax taxi tc tci td tdk team tech technology tel temasek
tennis teva tf tg th thd theater theatre tiaa tickets tienda tips tires tirol tj tjmaxx tjx tk tkmaxx tl tm
tmall tn to today tokyo tools top toray toshiba total tours town toyota toys tr trade trading training travel
travelers travelersinsurance trust trv tt tube tui tunes tushu tv tvs tw tz ua ubank ubs ug uk unicom
university uno uol ups us uy uz va vacations vana vanguard vc ve vegas ventures verisign versicherung vet vg
vi viajes video vig viking villas vin vip virgin visa vision viva vivo vlaanderen vn vodka volkswagen volvo
vote voting voto voyage vu wales walmart walter wang wanggou watch watches weather weatherchannel webcam weber
website wedding weibo weir wf whoswho wien wiki williamhill win windows wine winners wme wolterskluwer
woodside work works world wow ws wtc wtf xbox xerox xfinity xihuan xin xxx xyz yachts yahoo yamaxun yandex ye
yodobashi yoga yokohama you youtube yt yun za zappos zara zero zip zm zone zuerich zw'''.split())
NOT_TLD = set('sh py pl md so rs cc mk ps in zip mov id ini'.split())  # file extensions and code-ish suffixes
ALLOW = ['nextcloud.com', 'github.com', 'githubusercontent.com', 'docker.io', 'docker.com', 'ghcr.io', 'lscr.io',
         'quay.io', 'linuxserver.io', 'synology.com', 'php.net', 'mariadb.org', 'mariadb.com', 'mysql.com',
         'postgresql.org', 'redis.io', 'valkey.io', 'debian.org', 'ubuntu.com', 'alpinelinux.org', 'apache.org',
         'nginx.org', 'nginx.com', 'letsencrypt.org', 'lencr.org', 'w3.org', 'schema.org', 'mozilla.org', 'gnu.org',
         'python.org', 'collaboraoffice.com', 'collaboraonline.com', 'onlyoffice.com', 'googleapis.com',
         'gstatic.com', 'google.com', 'cloudflare.com', 'gravatar.com', 'jsdelivr.net', 'npmjs.org', 'pypi.org',
         'kernel.org', 'openssl.org', 'ntp.org', 'example.com', 'example.org', 'example.net', 'example',
         'invalid', 'test', 'localhost', 'sentry.io', 'zerossl.com', 'buypass.com', 'pebble', 'opencontainers.org',
         'json-schema.org', 'php-fig.org', 'microsoft.com', 'apple.com', 'mozilla.net', 'openssh.com', 'libssh.org',
         'synology.cn', 'clickatell.com', 'quickconnect.cn']
# suffixes whose labels belong to the user: keep suffix, pseudonymize the rest
USER_SUFFIX = ['synology.me', 'myds.me', 'diskstation.me', 'i234.me', 'myftp.biz', 'myftp.org', 'dscloud.biz',
               'dscloud.me', 'dscloud.mobi', 'dsmynas.com', 'dsmynas.net', 'dsmynas.org', 'familyds.com',
               'familyds.net', 'familyds.org', 'synology-ds.de', 'direct.quickconnect.to', 'quickconnect.to',
               'quickconnect.cn', 'myfritz.net', 'duckdns.org', 'dynv6.net', 'ddnss.de', 'spdns.de', 'no-ip.org',
               'no-ip.com', 'hopto.org', 'ddns.net', 'dyndns.org', 'freeddns.org', 'github.io', 'fritz.box',
               'home.arpa', 'local', 'lan', 'internal', 'localdomain', 'home']
GENERIC_LABELS = set('''www cloud nextcloud nc nas dsm office collabora onlyoffice talk turn stun signaling hpb
mail smtp imap webmail dav cal calendar files drive photos git api app apps admin portal proxy vpn auth sso id
login dev test staging backup media share push notify notify_push'''.split())
PUBLIC_DNS = {'1.1.1.1', '1.0.0.1', '8.8.8.8', '8.8.4.4', '9.9.9.9', '149.112.112.112', '208.67.222.222'}

# ---- pseudonym maps (kept in memory only) ------------------------------------
class P:
    reg, lbl, mail, ip4, ip6, mac, host, brand = {}, {}, {}, {}, {}, {}, {}, {}
stats = {'brand': 0, 'secret': 0, 'token': 0, 'pem': 0, 'domain': 0, 'email': 0, 'ip': 0, 'mac': 0, 'hostname': 0}

def allowed(d):
    return any(d == a or d.endswith('.' + a) for a in ALLOW)

def is_domain(d, tld):
    t = tld.lower()
    if t in NOT_TLD:
        return False
    return t in GTLD

def pseudo_label(l):
    if l in GENERIC_LABELS or l == '*':
        return l
    return P.lbl.setdefault(l, 'host%d' % (len(P.lbl) + 1))

def pseudo_domain(d):
    d = d.lower().rstrip('.')
    if allowed(d):
        return d
    for suf in USER_SUFFIX:
        if d == suf:
            return d
        if d.endswith('.' + suf):
            head = d[:-len(suf) - 1].split('.')
            return '.'.join(pseudo_label(x) for x in head) + '.' + suf
    labels = d.split('.')
    n = 3 if len(labels) >= 3 and len(labels[-1]) == 2 and labels[-2] in ('co', 'com', 'org', 'net', 'gov', 'ac', 'or', 'ne') else 2
    reg = '.'.join(labels[-n:])
    regp = P.reg.setdefault(reg, 'domain%d.example' % (len(P.reg) + 1))
    return '.'.join([pseudo_label(x) for x in labels[:-n]] + [regp])

def pseudo_email(m):
    local, _, dom = m.rpartition('@')
    if allowed(dom.lower()):
        return m
    return P.mail.setdefault(m.lower(), 'user%d@example.invalid' % (len(P.mail) + 1))

def is_public_ip(s):
    try:
        ip = ipaddress.ip_address(s)
    except ValueError:
        return None
    if s in PUBLIC_DNS:
        return None
    return ip if ip.is_global else None

def is_lan_ip(s):
    """Private addresses of the user's networks (LAN, VPN, containers): they
    describe the network and are replaced too. Loopback stays."""
    try:
        ip = ipaddress.ip_address(s)
    except ValueError:
        return None
    if ip.is_loopback or ip.is_unspecified or ip.is_multicast or s in PUBLIC_DNS:
        return None
    if ip.version == 4 and s.endswith('.0'):
        return None  # network addresses in rules (192.168.0.0/16) say nothing about the user
    return ip if (ip.is_private or ip.is_link_local) and not ip.is_global else None

# ---- canary collection (pass 1) ---------------------------------------------
secrets, domains, emails, ips, hostnames, struct_domains = set(), set(), set(), set(), set(), set()

def norm(v):
    return v.strip().rstrip(',;').strip().strip('"\'')

def redact_value(v):
    # keep surrounding quotes and a trailing comma so JSON/PHP/YAML stay parseable
    m = re.fullmatch(r'(\s*)(["\']?)(.*?)(["\']?)(\s*[,;]?\s*)', v, re.S)
    if not m:
        return '<REDACTED>'
    return m.group(1) + m.group(2) + '<REDACTED>' + m.group(4) + m.group(5)

def kv_iter(text):
    for rx in KV:
        for m in rx.finditer(text):
            k = m.group('k')
            v = m.group('v')
            if (ALWAYS_SECRET_K.match(k.strip()) or SENS_KEY.search(k)) and not safe_value(v):
                yield m

STRUCT_DOMAINS = [
    re.compile(r'server_name\s+([^;]+);'),
    re.compile(r'(?i)DNS:([A-Za-z0-9*.\-]+)'),
    re.compile(r'(?i)CN\s*=\s*([A-Za-z0-9*.\-]+)'),
    re.compile(r'''(?i)["'](?:fqdn|hostname|domain|domains|host|server_name|frontend_host|overwritehost|'''
               r'''overwrite\.cli\.url|url|common_name|desc|sub_domain|server_id|alias|trusted_domains|'''
               r'''mail_domain|mail_smtphost|NEXTCLOUD_TRUSTED_DOMAINS|OVERWRITEHOST|VIRTUAL_HOST|'''
               r'''LETSENCRYPT_HOST|APACHE_HOST|NC_DOMAIN|DOMAIN|SMTP_HOST)["']\s*(?:=>|:)\s*["']([^"']+)["']'''),
    re.compile(r'''(?i)(?:NEXTCLOUD_TRUSTED_DOMAINS|OVERWRITEHOST|OVERWRITECLIURL|VIRTUAL_HOST|LETSENCRYPT_HOST|'''
               r'''NC_DOMAIN|SMTP_HOST|DOMAIN|TRUSTED_PROXIES|APACHE_HOST|COLLABORA_HOST|server_name|hostname)'''
               r'''["']?[ \t]*[:=][ \t]*["']?([^"'\n#]+)'''),
]

def add_struct_domains(text):
    for rx in STRUCT_DOMAINS:
        for m in rx.finditer(text):
            for tok in re.split(r'[\s,]+', m.group(1)):
                tok = re.sub(r'^[a-z]+://', '', tok).split('/')[0].split(':')[0].strip('.').lower()
                if '.' in tok and not re.fullmatch(r'[\d.]+', tok) and not allowed(tok) and len(tok) >= 4:
                    domains.add(tok)
                    if is_domain(tok, tok.rsplit('.', 1)[-1]):
                        struct_domains.add(tok)

def collect(text):
    for m in kv_iter(text):
        v = norm(m.group('v'))
        if len(v) >= 4:
            secrets.add(v)
    add_struct_domains(text)
    for m in EMAIL.finditer(text):
        if not allowed(m.group(0).rpartition('@')[2].lower()):
            emails.add(m.group(0).lower())
    for m in DOMAIN.finditer(text):
        d = m.group(1).lower()
        if is_domain(d, m.group(2)) and not allowed(d) and not REVERSE_DNS.match(d):
            domains.add(d)
    for rx in (IPV4, IPV6):
        for m in rx.finditer(text):
            if is_public_ip(m.group(0)) or is_lan_ip(m.group(0)):
                ips.add(m.group(0).lower())

# ---- rewriting (pass 2) -----------------------------------------------------
def sub_ci(text, needle, repl, word=False):
    pat = re.escape(needle)
    if word:
        pat = r'(?<![\w.\-])' + pat + r'(?![\w\-])'
    return re.subn('(?i)' + pat, lambda _m: repl, text)

UUID = re.compile(r'[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}')

def looks_random(t):
    core = t.rstrip('=')
    if UUID.fullmatch(core):        # local object IDs, not secrets
        return False
    if re.fullmatch(r'[0-9a-fA-F\-]{32,}', core) and sum(c.isdigit() for c in core) >= 4:
        return True
    return bool(re.search(r'[a-z]', core) and re.search(r'[A-Z]', core) and re.search(r'\d', core))

REVERSE_DNS = re.compile(r'^(com|org|net|io|de|eu|ch|at|uk|fr|nl|sh|dev)\.[a-z0-9\-]+\.[a-z0-9\-]+')

def sanitize(text):
    text, n = PEM.subn('<REDACTED PEM BLOCK>', text); stats['pem'] += n
    # key/value secrets: replace value spans from the end so offsets stay valid
    for rx in KV:
        spans = []
        for m in rx.finditer(text):
            k, v = m.group('k'), m.group('v')
            if (ALWAYS_SECRET_K.match(k.strip()) or SENS_KEY.search(k)) and not safe_value(v):
                spans.append(m.span('v'))
        for a, b in reversed(spans):
            text = text[:a] + redact_value(text[a:b]) + text[b:]
        stats['secret'] += len(spans)
    # any leftover occurrence of a known secret value
    for s in sorted(secrets, key=len, reverse=True):
        if len(s) >= 6 and s in text:
            stats['secret'] += text.count(s)
            text = text.replace(s, '<REDACTED>')
    text = EMAIL.sub(lambda m: pseudo_email(m.group(0)), text)
    for d in sorted(domains, key=len, reverse=True):
        text, n = sub_ci(text, d, pseudo_domain(d), word=True); stats['domain'] += n
    def dom(m):
        d = m.group(1)
        if not is_domain(d, m.group(2)) or allowed(d.lower()) or REVERSE_DNS.match(d.lower()):
            return m.group(0)
        stats['domain'] += 1
        return pseudo_domain(d)
    text = DOMAIN.sub(dom, text)
    for h in sorted(hostnames, key=len, reverse=True):
        text, n = sub_ci(text, h, 'nas-host', word=True); stats['hostname'] += n
    for b in sorted(brands, key=len, reverse=True):
        text, n = sub_ci(text, b, P.brand.setdefault(b, 'brand%d' % (len(P.brand) + 1))); stats['brand'] += n
    def ip(m):
        s = m.group(0); ipo = is_public_ip(s)
        if not ipo:
            lan = is_lan_ip(s)
            if not lan:
                return s
            stats['ip'] += 1
            if lan.version == 4:
                return P.ip4.setdefault(s, '198.18.0.%d' % (len(P.ip4) + 1))
            return P.ip6.setdefault(s.lower(), 'fd00:db8::%x' % (len(P.ip6) + 1))
        stats['ip'] += 1
        if ipo.version == 4:
            return P.ip4.setdefault(s, '203.0.113.%d' % (len(P.ip4) + 1))
        return P.ip6.setdefault(s.lower(), '2001:db8::%x' % (len(P.ip6) + 1))
    text = IPV4.sub(ip, text)
    text = IPV6.sub(ip, text)
    def mac(m):
        stats['mac'] += 1
        return P.mac.setdefault(m.group(0).lower(), '02:00:00:00:00:%02x' % ((len(P.mac) + 1) % 256))
    text = MAC.sub(mac, text)
    def tok(m):
        t = m.group(0)
        if not looks_random(t):
            return t
        stats['token'] += 1
        return '<REDACTED-TOKEN>'
    text = TOKEN.sub(tok, text)
    return text

def sanitize_path(rel):
    out = []
    for part in rel.split('/'):
        p = part
        for h in hostnames:
            p = re.sub('(?i)' + re.escape(h), 'nas-host', p)
        for d in sorted(domains, key=len, reverse=True):
            p = re.sub('(?i)' + re.escape(d), pseudo_domain(d), p)
        for b in sorted(brands, key=len, reverse=True):
            p = re.sub('(?i)' + re.escape(b), P.brand.setdefault(b, 'brand%d' % (len(P.brand) + 1)), p)
        p = EMAIL.sub(lambda m: pseudo_email(m.group(0)), p)
        p = TOKEN.sub(lambda m: 'REDACTED-TOKEN' if looks_random(m.group(0)) else m.group(0), p)
        out.append(replace_fragments(p))
    return '/'.join(out)

def read(path):
    with open(path, 'rb') as f:
        return f.read().decode('utf-8', 'replace')

files = []
for root, _, names in os.walk(RAW):
    for n in names:
        files.append(os.path.join(root, n))
files.sort()

try:
    with open(os.path.join(CANARY, 'hostnames')) as f:
        for line in f:
            h = line.strip()
            if len(h) >= 3 and h.lower() not in ('localhost', 'diskstation', 'synology'):
                hostnames.add(h)
except OSError:
    pass

for p in files:
    collect(read(p))
domains = {d for d in domains if not allowed(d) and d not in USER_SUFFIX}

# brand names: the name part of every own domain (e.g. "example" of cloud.example.de)
# also hides it inside free text such as theming names or user names
brands = set()
for d in struct_domains:        # only names from configuration fields, not from free text
    if allowed(d) or d in USER_SUFFIX:
        continue
    labels = d.split('.')
    if any(d.endswith('.' + suf) for suf in USER_SUFFIX):
        continue
    n = 3 if len(labels) >= 3 and len(labels[-1]) == 2 and labels[-2] in ('co', 'com', 'org', 'net', 'gov', 'ac', 'or', 'ne') else 2
    if len(labels) >= n:
        b = labels[-n]
        if len(b) >= 5 and b not in GENERIC_LABELS:
            brands.add(b)

# truncated forms of known names: a description such as "cloud.example" or a
# shortened brand, or a log line cut inside a host name. The rewrite replaces
# exactly what the verification looks for, with the pseudonym of the name.
_frag = set()
FRAG_REPL = {}
for b in sorted(brands):
    for L in range(7, len(b)):
        _frag.add(re.escape(b[:L].lower()) + r'(?![a-z])')
        FRAG_REPL.setdefault(b[:L].lower(), P.brand.setdefault(b, 'brand%d' % (len(P.brand) + 1)))
for d in sorted(struct_domains):
    if allowed(d) or d in USER_SUFFIX:
        continue
    for L in range(max(10, len(d) // 2), len(d)):
        _frag.add(r'(?<![\w.\-])' + re.escape(d[:L].lower()) + r'(?![\w\-])')
        FRAG_REPL[d[:L].lower()] = pseudo_domain(d)
TRUNC = re.compile('|'.join(sorted(_frag, key=len, reverse=True))) if _frag else None
TRUNC_I = re.compile('(?i)(?:' + TRUNC.pattern + ')') if TRUNC else None
stats['fragment'] = 0

def replace_fragments(text):
    if not TRUNC_I:
        return text
    def frag(m):
        stats['fragment'] += 1
        return FRAG_REPL.get(m.group(0).lower(), '<REDACTED-NAME>')
    return TRUNC_I.sub(frag, text)

# partial leaks: every 8-character window of a secret that looks random
def mixed(w):
    classes = sum(bool(re.search(rx, w)) for rx in (r'[a-z]', r'[A-Z]', r'\d', r'[^A-Za-z0-9]'))
    return classes >= 3 and re.search(r'\d', w) and re.search(r'[A-Za-z]', w) and ' ' not in w

windows = set()
for sec in secrets:
    for i in range(0, max(0, len(sec) - 7)):
        w = sec[i:i + 8]
        if mixed(w) and 'REDACTED' not in w:
            windows.add(w)

def leaky(line):
    return any(line[i:i + 8] in windows for i in range(len(line) - 7))

stats['line'] = 0
def scrub_lines(text):
    # last line of defence: drop whole lines that still contain part of a secret
    out = []
    for line in text.split('\n'):
        if leaky(line):
            stats['line'] += 1
            out.append('<REDACTED LINE>')
        else:
            out.append(line)
    return '\n'.join(out)

for p in files:
    rel = os.path.relpath(p, RAW)
    dst = os.path.join(CLEAN, sanitize_path(rel))
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    with open(dst, 'w') as f:
        f.write(scrub_lines(replace_fragments(sanitize(read(p)))))

# ---- verification (pass 3) --------------------------------------------------
def bounded(ndl, cat):
    e = re.escape(ndl)
    if cat == 'brand':
        return e
    if cat == 'ip':
        return r'(?<![\w.:])' + e + r'(?![\w:]|\.\d)'
    if cat == 'email':
        return r'(?<![\w.+\-])' + e + r'(?![\w\-])'
    return r'(?<![\w.\-])' + e + r'(?![\w\-])'


checks = [('domain', d) for d in domains] + [('email', e) for e in emails] + \
         [('ip', i) for i in ips] + [('hostname', h) for h in hostnames] + [('brand', b) for b in brands]
full = [s for s in secrets if len(s) >= 6]
def where(text, pos):
    """Line and, if it is a plain word, the field of a hit; never the value."""
    start = text.rfind('\n', 0, pos) + 1
    head = text[start:pos]
    keys = re.findall(r'["\']?([A-Za-z_][A-Za-z_]{1,29})["\']?\s*(?:=>|[:=])', head) or re.findall(r'^\s*([A-Za-z_][A-Za-z_]{1,29})\b', head)
    key = keys[-1] if keys else ''
    shown = key and not (TRUNC and TRUNC.search(key.lower())) and not any(c[1].lower() in key.lower() for c in checks)
    return '%d%s' % (text[:pos].count('\n') + 1, ', field ' + key if shown else '')

hits = []
for root, _, names in os.walk(CLEAN):
    for n in names:
        p = os.path.join(root, n)
        rel = os.path.relpath(p, CLEAN)
        text = read(p)
        low = text.lower()
        for cat, ndl in checks:
            m = re.search(bounded(ndl.lower(), cat), low)
            if m:
                hits.append('%s:%s (%s)' % (rel, where(low, m.start()), cat))
            elif re.search(bounded(ndl.lower(), cat), rel.lower()):
                hits.append('%s:path (%s)' % (rel, cat))
        for sec in full:
            i = text.find(sec)
            if i >= 0:
                hits.append('%s:%d (secret)' % (rel, text[:i].count('\n') + 1))
        for ln, line in enumerate(text.split('\n'), 1):
            if leaky(line):
                hits.append('%s:%d (secret-part)' % (rel, ln))
        m = TRUNC.search(low) if TRUNC else None
        if m:
            hits.append('%s:%s (truncated-name)' % (rel, where(low, m.start())))

summary = ['nc-snapshot anonymization summary',
           'files: %d' % len(files)] + ['%s replaced: %d' % (k, v) for k, v in sorted(stats.items())] + [
           'distinct pseudonyms: %d registrable domains, %d host labels, %d mail addresses, %d public IPs' % (
               len(P.reg), len(P.lbl), len(P.mail), len(P.ip4) + len(P.ip6)),
           'secrets too short to verify (< 6 chars): %d' % len([s for s in secrets if len(s) < 6]),
           'verification hits: %d' % len(hits)]
with open(os.path.join(CLEAN, '_SUMMARY.txt'), 'w') as f:
    f.write('\n'.join(summary) + '\n')
sys.stderr.write('\n'.join(summary) + '\n')
if hits:
    sys.stderr.write('ABORT: raw values still present in the anonymized copy:\n  ' + '\n  '.join(sorted(set(hits))[:50]) + '\n')
    sys.exit(3)
PYEOF

python3 -I "$SAN" "$RAW" "$CLEAN" "$CANARY" || { log "verification failed, no output written"; exit 3; }
rm -rf "$RAW"

if [ "$LIST_ONLY" = 1 ]; then
    (cd "$CLEAN" && find . -type f | sort)
else
    tar -C "$CLEAN" -czf - .
fi
log "done"
