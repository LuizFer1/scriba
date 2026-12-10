#!/bin/sh
# Assina pacotes de release com a chave privada de SCRIBA_SIGNING_KEY e confere
# cada assinatura com a chave pública que vai embutida no aplicativo:
#
#   SCRIBA_SIGNING_KEY=... sh packaging/sign.sh target/dist/*.zip target/dist/*.tar.gz
#
# Sem a variável, ou sem a chave pública, falha sem produzir nada utilizável.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
[ "$#" -gt 0 ] || {
    echo "uso: sign.sh <pacote>..." >&2
    exit 2
}
[ -n "${SCRIBA_SIGNING_KEY:-}" ] || {
    echo "SCRIBA_SIGNING_KEY está vazia: nada foi assinado" >&2
    exit 1
}

signer() {
    cargo run --quiet --release --locked \
        --manifest-path "$root/Cargo.toml" -p scriba-core --example scriba-sign -- "$@"
}

signer sign "$@"
# Uma chave privada que não é par da pública embutida publicaria atualizações
# que nenhuma instalação aceita.
if ! signer verify "$root/packaging/update-public-key.txt" "$@"; then
    for package in "$@"; do rm -f "$package.sig"; done
    echo "a assinatura não confere com packaging/update-public-key.txt" >&2
    exit 1
fi
