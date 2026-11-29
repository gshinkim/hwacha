#!/bin/sh
# Install the optional local Skill router in its own Python environment.
set -eu
layla_home=${HWACHA_LAYLA:-"$HOME/Library/Application Support/Hwacha/layla"}
case "$layla_home" in
  '~/'*) layla_home="$HOME/${layla_home#\~/}" ;;
esac
weights=https://github.com/gshinkim/SB-modeling-agent/releases/download/layla-v1/layla-checkpoint.tar

mkdir -p "$layla_home"
setup_lock="$layla_home/.setup-lock"
if ! mkdir "$setup_lock"; then
  echo "Layla setup is already running or could not create $setup_lock" >&2
  exit 1
fi
trap 'rm -rf "$setup_lock"' EXIT
trap 'exit 1' HUP INT TERM

if [ ! -x "$layla_home/.venv/bin/python" ]; then
  python3 -m venv "$layla_home/.venv"
fi
"$layla_home/.venv/bin/python" -m pip install laya==0.3.20

if [ ! -f "$layla_home/checkpoint/model.safetensors" ]; then
  staging="$setup_lock/staging"
  mkdir "$staging"
  curl -fL --retry 3 --output "$staging/weights.tar" "$weights"
  tar -xf "$staging/weights.tar" -C "$staging"
  test -s "$staging/checkpoint/model.safetensors"
  # Publish only after the download and extraction finish.
  if [ ! -f "$layla_home/checkpoint/model.safetensors" ]; then
    rm -rf "$layla_home/checkpoint"
    mv "$staging/checkpoint" "$layla_home/"
  fi
fi
