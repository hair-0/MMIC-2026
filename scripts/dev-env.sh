# Source from bash or zsh. Keep the toolchain and downloaded crates in this workspace.
if [ -n "${ZSH_VERSION:-}" ]; then
    _mmic_source="${(%):-%x}"
else
    _mmic_source="${BASH_SOURCE[0]}"
fi
MMIC_ROOT="$(cd "$(dirname "$_mmic_source")/.." && pwd)"
unset _mmic_source
export MMIC_ROOT
if [ "${MMIC_DEV_CONTAINER:-}" = 1 ]; then
    export FRANKA_PYTHON=/opt/mmic/venv/bin/python
    return 0
fi
export CARGO_HOME="$MMIC_ROOT/.dev/cargo" RUSTUP_HOME="$MMIC_ROOT/.dev/rustup"
export PATH="$CARGO_HOME/bin:$MMIC_ROOT/.venv/bin:$PATH"
export FRANKA_PYTHON="$MMIC_ROOT/.venv/bin/python"
export MMIC_STATE_SOCKET="$MMIC_ROOT/.run/state.sock"
