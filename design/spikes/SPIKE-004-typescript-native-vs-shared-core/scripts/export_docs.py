"""Write the random documents of SPIKE-003's differential generator to JSON Lines, for the TypeScript differential.
usage: export_docs.py OUT N SEED [--truncate]"""
import json, random, sys

TRUNCATE = "--truncate" in sys.argv  # read before importing the generator, which removes the flag from sys.argv
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "SPIKE-003-python-native-vs-shared-core" / "scripts"))
import differential as d

args = [a for a in sys.argv[1:] if a != "--truncate"]
out, n, seed = args[0], int(args[1]), int(args[2])
d.TRUNCATE = TRUNCATE
rng = random.Random(seed)
with open(out, "w") as f:
    for _ in range(n):
        f.write(json.dumps(d.doc(rng)) + "\n")
