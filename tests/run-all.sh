#!/usr/bin/env bash
#
# Run the whole Phase I gate, in order, in one command.
#
#   ./tests/run-all.sh
#
# Exits 0 only if every suite passes. This is the command that decides whether
# Phase I is accepted, so it must do everything the gate claims:
#
#   * it BUILDS first (./build.sh). run.sh boots whatever is in dist/ right now
#     and does not check it is current, so without the build a stale dist/ makes
#     the positive boot pass on code nobody built this run.
#   * it runs every suite, not a subset: the A/B matrix, the power-cut matrix,
#     the screen captures and the boot manager captures included.
#   * it sets its own toolchain environment, so it behaves the same from a
#     login shell, a cron job or a fresh session.
#
# Order: static checks, build, positive boot, then the suites that depend on a
# real boot. screens.sh and bootmenu.sh go last on purpose: they overwrite the
# committed PNGs under artifacts/screens/, so a run that dies early must not
# have already replaced the evidence.
#
# Runtime: about an hour on the team build machine — the power-cut matrix and
# the firmware matrix are the slow halves.
#
# Environment set here:
#   CARGO_TARGET_DIR  /opt/argus-target (large volume; /home is small)
#   PATH              /opt/rust/cargo/bin prepended, for cargo/rustup

set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/opt/argus-target}"
case ":$PATH:" in
    *:/opt/rust/cargo/bin:*) ;;
    *) PATH="/opt/rust/cargo/bin:$PATH" ;;
esac
export PATH

RESULTS=()
overall=0
STARTED=$SECONDS

step() {
    local name="$1"; shift
    local t0=$SECONDS
    printf '\n\033[1m=== %s ===\033[0m\n' "$name"
    if "$@"; then
        RESULTS+=("PASS  $name  ($((SECONDS - t0))s)")
    else
        RESULTS+=("FAIL  $name  ($((SECONDS - t0))s)")
        overall=1
    fi
}

printf '\033[1m[run-all] %s\033[0m\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
printf '[run-all] CARGO_TARGET_DIR=%s\n' "$CARGO_TARGET_DIR"

# 0. static checks first: they are instant and catch the class of bug that
#    already cost this project two sessions.
step "protocol GUIDs" python3 "$ROOT/tests/protocol-guid.py" "$ROOT/bootloader/src/efi.rs"

# 1. build. Before anything boots: a stale dist/ would make the positive boot
#    prove the wrong code. If this fails, the boot below is meaningless.
step "build" "$ROOT/build.sh"

# 2. the positive boot. Everything else is meaningless if this fails.
step "boot (positive)" "$ROOT/run.sh"

# 3. the crypto known-answer tests: the verifier has to be proven before the
#    tests that rely on it mean anything.
step "crypto known-answer tests" "$ROOT/tests/crypto-kat.sh"

# 4. the signed-manifest security chain, one attack per case.
step "manifest security chain (negative)" "$ROOT/tests/manifest-tests.sh"

# 4b. key revocation: the revocation list, the floor-driven activation and the
#     declared limits (spec/boot-key-revocation-v1.md §11, K01-K11).
step "key revocation (K01-K11)" "$ROOT/tests/keyrev-tests.sh"

# 5. negative tests.
step "corrupted ELF kernels" "$ROOT/tests/negative-tests.sh"
step "broken kernel exit status" "$ROOT/tests/break-kernel.sh"
step "BootInfo checksum refusal" "$ROOT/tests/bootinfo-checksum.sh"

# 6. the availability half: AB.META format and read rules, then the power-cut
#    matrix. Both boot many times and take the longest after the firmware matrix.
step "A/B metadata format and read rules (T01-T08)" "$ROOT/tests/ab-tests.sh"
step "power-cut matrix (W0-W8)" "$ROOT/tests/powercut-tests.sh"

# 7. firmware matrix. Slowest.
step "firmware matrix" "$ROOT/tests/firmware-matrix.sh"

# 8. screen captures. Last: they overwrite the committed PNGs in artifacts/.
step "boot screens (screendump)" "$ROOT/tests/screens.sh"

# 9. boot manager captures, at both accepted resolutions. Also overwrite PNGs.
step "boot manager screen (default mode)" "$ROOT/tests/bootmenu.sh"
step "boot manager screen (1366x768)" env FORCE_MODE=1366x768 "$ROOT/tests/bootmenu.sh"

ELAPSED=$((SECONDS - STARTED))

printf '\n\033[1m[run-all] summary\033[0m\n'
for r in "${RESULTS[@]}"; do printf '  %s\n' "$r"; done
printf '  total %dm %02ds\n' $((ELAPSED / 60)) $((ELAPSED % 60))

printf '\n'
if [ "$overall" -ne 0 ]; then
    printf '\033[1;31m[run-all] FAILED\033[0m — see the logs above and artifacts/\n'
    exit 1
fi
printf '\033[1;32m[run-all] ALL TESTS PASSED\033[0m\n'
exit 0
