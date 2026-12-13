cat > report.sh <<'SCRIPT'
#!/bin/sh
while IFS="$(printf '\t')" read -r status title; do
    if [ "$status" = late ]; then
        printf '%s\n' "$title"
    fi
done | LC_ALL=C sort -u
SCRIPT
