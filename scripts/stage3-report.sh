#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
prefix=${1:-stage3}
tw=./target/release/triwizard
mkdir -p .cache reports
# Keep each archived HEX row byte-for-byte, including its 10-tick control.
python3 - <<'PY'
import json
from pathlib import Path
rows = [s for s in Path('results/stage2-baseline.jsonl').read_bytes().splitlines(keepends=True)
        if json.loads(s)['engine'] == 'hex']
assert len(rows) == 13
Path('.cache/stage2-hex.jsonl').write_bytes(b''.join(rows))
PY
for suffix in chain ibc deadflags regpin core trace bounded magic; do
    label="$prefix-$suffix"
    "$tw" compare --baseline .cache/stage2-hex.jsonl --candidate "$label"
done | tee "reports/$prefix-compare.txt"
"$tw" report --format html --input stage2-baseline "$prefix"-{chain,ibc,deadflags,regpin,core,trace,bounded,magic,profile} \
    --output "reports/$prefix-ablation.html"
