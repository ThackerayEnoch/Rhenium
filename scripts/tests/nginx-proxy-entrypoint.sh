#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
entrypoint=$root/deploy/nginx/15-rhenium-proxy.sh
work=$(mktemp -d)
output=$work/proxy.inc
trap 'rm -rf "$work"' 0
trap 'exit 1' HUP INT TERM

render() {
    RHENIUM_NGINX_PROXY_INC=$output NGINX_TRUSTED_PROXIES=$1 \
        AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=$2 NGINX_REAL_IP_HEADER=$3 "$entrypoint"
}

fail() {
    printf '%s\n' "$*" >&2
    exit 1
}

reject() {
    if render "$1" "$2" "$3" > "$work/reject.log" 2>&1; then
        fail 'Invalid input was accepted'
    fi
    cmp "$output" "$work/original" || fail 'Invalid input replaced the include'
}

# config_tests.rs reads this same matrix. An empty expected value denotes rejection.
cidr_cases() {
    cat <<'CASES'
# BEGIN CIDR CASES
172.16.226.97|172.16.226.97/32
172.16.226.97/32|172.16.226.97/32
172.16.226.0/24|172.16.226.0/24
0.0.0.0/1|0.0.0.0/1
255.255.255.255|255.255.255.255/32
192.0.2.2/31|192.0.2.2/31
 192.0.2.1 |192.0.2.1/32
::|::/128
::1|::1/128
::/1|::/1
2001:0DB8:0:0:0:0:0:0/32|2001:db8::/32
2001:DB8::1/128|2001:db8::1/128
2001:db8:0:0:1:0:0:1|2001:db8::1:0:0:1/128
2001:db8:0:1:2:3:4:5|2001:db8:0:1:2:3:4:5/128
1:2:3:4:5:6:7::|1:2:3:4:5:6:7:0/128
2001:db8::2/127|2001:db8::2/127
::c000:201|::c000:201/128
::fffe:0:0/96|::fffe:0:0/96
::/0|
0.0.0.0/0|
01.2.3.4|
1.2.03.4|
256.0.0.1|
127.1|
1.2.3.|
172.16.226.97/24|
192.0.2.3/31|
192.0.2.0/024|
192.0.2.0/+24|
192.0.2.0/33|
192.0.2.0/|
192.0.2.0/24/|
192.0. 2.1|
::ffff:172.16.226.97|
2001:db8::192.0.2.1|
::ffff:ac10:e261|
0:0:0:0:0000:FFFF:0:0/96|
::ffff:0:0/95|
2001:db8::1/32|
2001:db8::1/127|
2001:db8::/032|
2001:db8::/+32|
2001:db8::/129|
2001:db8::/|
2001:db8::/32/|
2001:db8:::1|
2001::db8::1|
:1:2:3:4:5:6:7|
1:2:3:4:5:6:7:8:|
1:2:3:4:5:6:7:8::|
1:2:3:4:5:6:7|
1:2:3:4:5:6:7:8:9|
2001:db8::00001|
2001:db8::g|
fe80::1%eth0|
not-an-ip|
172.16.226.97,|
,172.16.226.97|
172.16.226.97,,192.0.2.1|
172.16.226.97, ,192.0.2.1|
172.16.226.97; include /tmp/example;|
172.16.226.97 { default 1; }|
"172.16.226.97"|
'172.16.226.97'|
# END CIDR CASES
CASES
}

static_tests() {
    (
        unset NGINX_TRUSTED_PROXIES AUTH_LOGIN_GUARD_IP_EXEMPT_LIST NGINX_REAL_IP_HEADER
        RHENIUM_NGINX_PROXY_INC=$output "$entrypoint"
    )
    cat > "$work/expected" <<'CONFIG'
geo $realip_remote_addr $rhenium_from_trusted_proxy {
    default 0;
}
geo $rhenium_rate_limit_exempt {
    default 0;
}
CONFIG
    cmp "$output" "$work/expected"
    blank=$(printf ' \t\n\v\f\r')
    render "$blank" "$blank" ''
    cmp "$output" "$work/expected"

    cidr_cases | sed '1d;$d' | while IFS='|' read -r raw canonical; do
        if [ -z "$canonical" ]; then
            cp "$output" "$work/original"
            reject "$raw" '192.0.2.1' 'X-Real-IP'
            reject '192.0.2.1' "$raw" 'X-Real-IP'
        else
            case "$canonical" in
                *:*/128) address=${canonical%/*} ;;
                *:*) address=$canonical ;;
                */32) address=${canonical%/*} ;;
                *) address=$canonical ;;
            esac
            render "$raw" "$raw" ''
            grep -Fx "set_real_ip_from $address;" "$output" > /dev/null
            [ "$(grep -Fxc "    $address 1;" "$output")" -eq 2 ]
        fi
    done

    render ' 127.0.0.1/32,2001:0DB8::/32,127.0.0.1,2001:db8:0::/32 ' \
        '172.16.226.97, 172.16.226.97/32, ::1/128, 0:0:0:0:0:0:0:1' 'X-Real-IP'
    cat > "$work/expected" <<'CONFIG'
set_real_ip_from 127.0.0.1;
set_real_ip_from 2001:db8::/32;
real_ip_header X-Real-IP;
real_ip_recursive on;
geo $realip_remote_addr $rhenium_from_trusted_proxy {
    default 0;
    127.0.0.1 1;
    2001:db8::/32 1;
}
geo $rhenium_rate_limit_exempt {
    default 0;
    172.16.226.97 1;
    ::1 1;
}
CONFIG
    cmp "$output" "$work/expected"
    cp "$output" "$work/original"
    for header in Forwarded x-real-ip ' X-Real-IP' 'X-Real-IP; include /tmp/example;'; do
        reject '127.0.0.1' '172.16.226.97' "$header"
    done
    reject "$(printf '172.16.\t226.97')" '' ''
    reject '' "$(printf '172.16.\001226.97')" ''
    reject '' '172.16.\t226.97' ''
    reject '' "$(printf '172.16.226.97\ninclude /tmp/example;')" ''
    render '127.0.0.1' '' 'X-Forwarded-For'
    grep -Fx 'real_ip_header X-Forwarded-For;' "$output" > /dev/null
    printf '%s\n' 'Nginx proxy entrypoint static tests passed'
}

container() {
    "${RHENIUM_NGINX_TEST_ENGINE:-docker}" "$@"
}

runtime_cleanup() {
    container rm -f "$edge" "$upstream" >/dev/null 2>&1 || :
    container network rm "$network" >/dev/null
    rm -rf "$work"
}

start_edge() {
    container run -d --name "$edge" --network "$network" \
        -v "$work/prod.conf:/etc/nginx/conf.d/default.conf:ro,Z" \
        -v "$work/entrypoint.sh:/docker-entrypoint.d/15-rhenium-proxy.sh:ro,Z" \
        -e "NGINX_TRUSTED_PROXIES=$1" -e "AUTH_LOGIN_GUARD_IP_EXEMPT_LIST=$2" \
        -e "NGINX_REAL_IP_HEADER=$3" "$image" >/dev/null
    for attempt in 1 2 3 4 5 6 7 8 9 10; do
        if container exec "$edge" wget -qO- http://127.0.0.1/health 2>/dev/null; then
            return
        fi
        sleep 1
    done
    container logs "$edge" >&2
    fail 'Runtime Nginx failed to become healthy'
}

probe() {
    # args: peer, destination, route, XFF, X-Real-IP, XFP, expected IP, expected protocol
    response=$(container exec "$1" wget -qO- \
        --header "X-Forwarded-For: $4" --header "X-Real-IP: $5" \
        --header "X-Forwarded-Proto: $6" "http://$2$3")
    printf '%s\n' "$response" | grep -Fx "ip=$7" >/dev/null
    printf '%s\n' "$response" | grep -Fx "proto=$8" >/dev/null
    printf '%s\n' "$response" | grep -Fx "xff=$4, $7" >/dev/null
}

burst() {
    # args: peer, destination, route, XFF, expected behavior
    # Run the requests inside the peer to avoid paying container exec latency per request.
    statuses=$(container exec "$1" sh -eu -c '
        for worker in 1 2 3 4 5 6 7 8; do
            (
                for request in 1 2 3 4 5 6 7 8 9 10 11 12; do
                    response=$(wget -SO /dev/null --header "X-Forwarded-For: $2" \
                        --header "X-Forwarded-Proto: https" "$1" 2>&1) || :
                    status=$(printf "%s\n" "$response" | awk "/^[[:space:]]*HTTP\// { print \$2; exit }")
                    printf "%s\n" "${status:-failed}"
                done
            ) &
        done
        wait
    ' sh "http://$2$3" "$4")
    if ! printf '%s\n' "$statuses" | awk -v expected="$5" '
        $0 == "200" { accepted++; next }
        $0 == "503" { limited++; next }
        { unexpected++ }
        END {
            if (NR != 96 || unexpected || !accepted)
                exit 1
            if ((expected == "limit") != (limited > 0))
                exit 1
            printf "%d accepted, %d rate-limited\n", accepted, limited
        }
    '; then
        fail "Unexpected burst result on $3 for $4 ($5)"
    fi
}

both_limits() {
    for route in /api/auth/login /api/probe; do
        printf '%s %s (%s)\n' "$4" "$route" "$5"
        burst "$1" "$2" "$route" "$3" "$5"
    done
}

runtime_tests() {
    image=docker.io/library/nginx:1.27-alpine
    name=rhenium-proxy-test-${work##*.}
    network=$name-net
    upstream=$name-upstream
    edge=$name-edge

    mkdir -p "$work/parity/deploy/nginx" "$work/parity/scripts/tests"
    cp "$entrypoint" "$work/parity/deploy/nginx/"
    cp "$0" "$work/parity/scripts/tests/"
    container run --rm --network none --entrypoint sh \
        -v "$work/parity:/parity:ro,Z" "$image" /parity/scripts/tests/nginx-proxy-entrypoint.sh

    cp "$entrypoint" "$work/entrypoint.sh"
    cp "$root/deploy/nginx/prod.conf" "$work/prod.conf"
    cat > "$work/echo.conf" <<'CONFIG'
server {
    listen 8080;
    location = /health { return 200 "ok\n"; }
    location / {
        default_type text/plain;
        return 200 "ip=$http_x_real_ip\nproto=$http_x_forwarded_proto\nxff=$http_x_forwarded_for\n";
    }
}
CONFIG
    container network create --internal "$network" >/dev/null
    trap 'runtime_cleanup' 0
    container run -d --name "$upstream" --network "$network" --network-alias rhenium-api \
        -v "$work/echo.conf:/etc/nginx/conf.d/default.conf:ro,Z" "$image" >/dev/null
    peer_ip=$(container inspect --format '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' "$upstream")
    [ -n "$peer_ip" ] || fail 'Could not inspect the isolated peer address'

    start_edge '127.0.0.1' '172.16.226.97' 'X-Forwarded-For'
    loopback=127.0.0.1
    probe "$edge" "$loopback" /api/auth/login '192.0.2.10' '198.51.100.50' https '192.0.2.10' https
    both_limits "$edge" "$loopback" '192.0.2.10' 'trusted normal IP' limit
    probe "$edge" "$loopback" /api/auth/login '172.16.226.97' '198.51.100.50' https '172.16.226.97' https
    both_limits "$edge" "$loopback" '172.16.226.97' 'trusted WebVPN IP' exempt
    probe "$upstream" "$edge" /api/probe '172.16.226.97' '172.16.226.97' https "$peer_ip" http
    both_limits "$upstream" "$edge" '172.16.226.97' 'untrusted direct peer' limit
    probe "$edge" "$loopback" /api/probe '172.16.226.97, 8.8.8.8' '172.16.226.97' https '8.8.8.8' https
    both_limits "$edge" "$loopback" '172.16.226.97, 8.8.8.8' 'trusted proxy with spoofed WebVPN prefix' limit
    probe "$edge" "$loopback" /api/probe '10.2.3.4, 172.16.226.97' '10.2.3.4' https '172.16.226.97' https
    both_limits "$edge" "$loopback" '10.2.3.4, 172.16.226.97' 'trusted proxy with WebVPN peer' exempt
    container rm -f "$edge" >/dev/null

    start_edge '' '' ''
    probe "$edge" "$loopback" /api/probe '172.16.226.97' '172.16.226.97' https "$loopback" http
    both_limits "$edge" "$loopback" '172.16.226.97' 'empty exemption and trust lists' limit
    container rm -f "$edge" >/dev/null

    start_edge '127.0.0.1' '172.16.226.97' 'X-Real-IP'
    probe "$edge" "$loopback" /api/probe '198.51.100.50' '172.16.226.97' https '172.16.226.97' https
    probe "$edge" "$loopback" /api/probe '198.51.100.50' '172.16.226.97' http '172.16.226.97' http
    probe "$edge" "$loopback" /api/probe '198.51.100.50' '172.16.226.97' 'https, http' '172.16.226.97' https
    probe "$edge" "$loopback" /api/probe '198.51.100.50' '172.16.226.97' invalid '172.16.226.97' http
    printf '%s\n' 'Nginx proxy runtime tests passed'
}

case "${1:-}" in
    '') static_tests ;;
    --runtime) runtime_tests ;;
    *) fail "Usage: $0 [--runtime]" ;;
esac
