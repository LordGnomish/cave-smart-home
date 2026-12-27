import json
import unittest
from pathlib import Path
from oracle import run
class FixtureTest(unittest.TestCase):
    def test_exact_vectors(self):
        cases=json.loads(Path(__file__).with_name('fixtures.json').read_text())['cases']
        self.assertEqual(len(cases),40)
        self.assertEqual(len({c['name'] for c in cases}),40)
        for c in cases:
            with self.subTest(case=c['name']):
                self.assertEqual(run(c['events']),c['expected'])
if __name__=='__main__':unittest.main()
