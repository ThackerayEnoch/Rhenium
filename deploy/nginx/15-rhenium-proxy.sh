#!/bin/sh
set -eu

target=${RHENIUM_NGINX_PROXY_INC:-/etc/nginx/conf.d/rhenium-proxy.inc}
case "$target" in
    /*) ;;
    *) target=./$target ;;
esac
header=${NGINX_REAL_IP_HEADER:-X-Forwarded-For}
case "$header" in
    X-Forwarded-For|X-Real-IP) ;;
    *) printf '%s\n' 'Invalid NGINX_REAL_IP_HEADER' >&2; exit 1 ;;
esac

if [ -d "$target" ]; then
    printf '%s\n' 'RHENIUM_NGINX_PROXY_INC must name a file' >&2
    exit 1
fi
tmp=$(mktemp "$target.XXXXXXXX")
trap 'rm -f "$tmp"' 0
trap 'exit 1' HUP INT TERM

# Read list values through ENVIRON so awk does not decode backslash escapes.
LC_ALL=C awk -v header="$header" '
    function trim(value) {
        sub(/^[[:space:]]+/, "", value)
        sub(/[[:space:]]+$/, "", value)
        return value
    }

    function decimal(value, max) {
        return value ~ /^(0|[1-9][0-9]*)$/ && value + 0 <= max
    }

    function zero_host_bits(groups, count, width, prefix,    i, host, unit) {
        for (i = 1; i <= count; i++) {
            host = i * width - prefix
            if (host >= width && groups[i] != 0)
                return 0
            if (host > 0 && host < width) {
                unit = 2 ^ host
                if (groups[i] % unit != 0)
                    return 0
            }
        }
        return 1
    }

    function ipv4(address, prefix,    groups, i) {
        if (split(address, groups, /[.]/) != 4)
            return ""
        for (i = 1; i <= 4; i++) {
            if (!decimal(groups[i], 255))
                return ""
        }
        if (!zero_host_bits(groups, 4, 8, prefix))
            return ""
        return address
    }

    function hex_groups(text, groups,    n, i, j, value, group) {
        if (text == "")
            return 0
        n = split(tolower(text), groups, ":")
        for (i = 1; i <= n; i++) {
            group = groups[i]
            if (length(group) > 4 || group !~ /^[0-9a-f]+$/)
                return -1
            value = 0
            for (j = 1; j <= length(group); j++)
                value = value * 16 + index("0123456789abcdef", substr(group, j, 1)) - 1
            groups[i] = value
        }
        return n
    }

    function format_ipv6(groups,    best, size, i, start, run, result) {
        # Compress the longest run of at least two zero groups, preferring the first.
        size = 1
        for (i = 1; i <= 8; i++) {
            if (groups[i] == 0) {
                if (run == 0)
                    start = i
                if (++run > size) {
                    best = start
                    size = run
                }
            } else {
                run = 0
            }
        }
        for (i = 1; i <= 8; i++) {
            if (i == best) {
                result = result "::"
                i += size - 1
            } else {
                if (result != "" && substr(result, length(result), 1) != ":")
                    result = result ":"
                result = result sprintf("%x", groups[i])
            }
        }
        return result
    }

    function ipv6(address, prefix,    pos, left, right, n, m, groups, i) {
        pos = index(address, "::")
        if (pos) {
            n = hex_groups(substr(address, 1, pos - 1), left)
            m = hex_groups(substr(address, pos + 2), right)
            if (n < 0 || m < 0 || n + m >= 8)
                return ""
        } else {
            n = hex_groups(address, left)
            if (n != 8)
                return ""
            m = 0
        }
        for (i = 1; i <= n; i++)
            groups[i] = left[i]
        for (i = n + 1; i <= 8 - m; i++)
            groups[i] = 0
        for (i = 1; i <= m; i++)
            groups[8 - m + i] = right[i]

        if (groups[1] == 0 && groups[2] == 0 && groups[3] == 0 &&
            groups[4] == 0 && groups[5] == 0 && groups[6] == 65535)
            return ""
        if (!zero_host_bits(groups, 8, 16, prefix))
            return ""
        return format_ipv6(groups)
    }

    function cidr(raw,    parts, n, v6, width, prefix, address) {
        n = split(raw, parts, "/")
        if (n < 1 || n > 2)
            return ""
        v6 = index(parts[1], ":") != 0
        width = v6 ? 128 : 32
        prefix = width
        if (n == 2) {
            if (!decimal(parts[2], width) || parts[2] == "0")
                return ""
            prefix = parts[2] + 0
        }
        address = v6 ? ipv6(parts[1], prefix) : ipv4(parts[1], prefix)
        if (address == "")
            return ""
        # Render host entries as bare addresses, including explicit /32 or /128.
        return prefix == width ? address : address "/" prefix
    }

    function read_list(name, entries,    value, parts, n, i, entry, count, seen) {
        value = trim(ENVIRON[name])
        if (value == "")
            return 0
        n = split(value, parts, ",")
        for (i = 1; i <= n; i++) {
            entry = cidr(trim(parts[i]))
            if (entry == "") {
                printf "Invalid %s entry %d\n", name, i
                return -1
            }
            if (!(entry in seen)) {
                seen[entry] = 1
                entries[++count] = entry
            }
        }
        return count
    }

    function geo(declaration, entries, count,    i) {
        print declaration " {"
        print "    default 0;"
        for (i = 1; i <= count; i++)
            print "    " entries[i] " 1;"
        print "}"
    }

    BEGIN {
        trusted_count = read_list("NGINX_TRUSTED_PROXIES", trusted)
        if (trusted_count < 0)
            exit 1
        exempt_count = read_list("AUTH_LOGIN_GUARD_IP_EXEMPT_LIST", exempt)
        if (exempt_count < 0)
            exit 1
        if (trusted_count) {
            for (i = 1; i <= trusted_count; i++)
                print "set_real_ip_from " trusted[i] ";"
            print "real_ip_header " header ";"
            print "real_ip_recursive on;"
        }
        geo("geo $realip_remote_addr $rhenium_from_trusted_proxy", trusted, trusted_count)
        geo("geo $rhenium_rate_limit_exempt", exempt, exempt_count)
    }
' > "$tmp" || {
    cat "$tmp" >&2
    exit 1
}

mv -f "$tmp" "$target"
