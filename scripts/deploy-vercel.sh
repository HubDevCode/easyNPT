#!/usr/bin/env bash
# Ricompila la web app e la pubblica su Vercel (progetto easy-npt → https://easy-npt.vercel.app).
# Requisiti: quelli di build-web.sh, più la CLI di Vercel (npm i -g vercel) con l'accesso fatto (vercel login).
# Uso:  ./scripts/deploy-vercel.sh          produzione
#       ./scripts/deploy-vercel.sh --anteprima   solo un indirizzo di prova
set -euo pipefail
cd "$(dirname "$0")/.."
PROGETTO="${VERCEL_PROJECT:-easy-npt}"
./scripts/build-web.sh
if [ "${1:-}" = "--anteprima" ]; then
  vercel deploy dist/web --yes --project "$PROGETTO"
else
  vercel deploy dist/web --prod --yes --project "$PROGETTO"
fi
