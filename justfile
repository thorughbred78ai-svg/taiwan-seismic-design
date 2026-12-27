# Common development tasks. Run `just` to list recipes.

# List available recipes
default:
    @just --list

# Type/build check without producing release artifacts
check:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -f Cargo.toml ]; then
        cargo check --all-targets
    elif [ -f package.json ]; then
        npm run check --if-present
    elif [ -f pyproject.toml ] || [ -f requirements.txt ] || [ -d src ]; then
        python3 -m compileall -q src scripts telegram 2>/dev/null || python3 -m compileall -q .
    else
        echo "No Cargo.toml, package.json, or Python project detected; nothing to check."
    fi

# Run the test suite
test:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -f Cargo.toml ]; then
        cargo test
    elif [ -f package.json ]; then
        npm run test --if-present
    elif [ -f pyproject.toml ] || [ -f requirements.txt ] || [ -d tests ]; then
        if command -v pytest >/dev/null 2>&1; then
            pytest -q
        else
            echo "pytest not found; skipping Python tests."
        fi
    else
        echo "No Cargo.toml, package.json, or Python project detected; nothing to test."
    fi

# Build release artifacts
build:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -f Cargo.toml ]; then
        cargo build --release
    elif [ -f package.json ]; then
        npm run build --if-present
    elif [ -f pyproject.toml ] || [ -f requirements.txt ]; then
        echo "Python project: no build step defined."
    else
        echo "No Cargo.toml, package.json, or Python project detected; nothing to build."
    fi

# Format source and TOML files
fmt:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -f Cargo.toml ]; then
        cargo fmt
    elif [ -f package.json ]; then
        npm run format --if-present
    elif command -v ruff >/dev/null 2>&1; then
        ruff format .
    else
        echo "No formatter detected for this project type."
    fi
    if command -v taplo >/dev/null 2>&1 && git ls-files '*.toml' | grep -q .; then
        taplo fmt
    fi

# Spell-check (typos) and TOML format check (taplo), when tools are installed
lint:
    #!/usr/bin/env bash
    set -euo pipefail
    if command -v typos >/dev/null 2>&1; then
        typos
    else
        echo "typos not found; skipping spell check."
    fi
    if command -v taplo >/dev/null 2>&1; then
        if git ls-files '*.toml' | grep -q .; then
            taplo fmt --check
        else
            echo "No TOML files; skipping taplo."
        fi
    else
        echo "taplo not found; skipping TOML format check."
    fi

# Audit dependencies for known vulnerabilities
audit:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -f Cargo.toml ]; then
        if command -v cargo-audit >/dev/null 2>&1; then
            cargo audit
        else
            echo "cargo-audit not found; install it to run 'cargo audit'."
        fi
    elif [ -f package.json ]; then
        npm audit
    elif [ -f pyproject.toml ] || [ -f requirements.txt ]; then
        if command -v pip-audit >/dev/null 2>&1; then
            pip-audit
        else
            echo "pip-audit not found; install it to audit Python dependencies."
        fi
    else
        echo "No Cargo.toml, package.json, or Python project detected; nothing to audit."
    fi

# Show sccache statistics, when sccache is installed
cache-stats:
    #!/usr/bin/env bash
    set -euo pipefail
    if command -v sccache >/dev/null 2>&1; then
        sccache --show-stats
    else
        echo "sccache not found; no cache statistics available."
    fi
