"""What `put` and `back` of house_release.py do when everything is right."""
from deploy.release_trial import Trial
from deploy.release_trial import Version


class HouseReleaseTests(Trial):
    def setUp(self):
        super().setUp()
        self.seeds = {}

    def install(self, name, seed):
        done = self.put(name, Version(seed))
        self.assertEqual(done.code, 0, done.says)
        self.seeds[name] = seed

    def refused(self, act, *words):
        before = self.state()
        done = act(*words)
        self.assertEqual(done.code, 1, done.says)
        self.assertEqual(self.state(), before)

    def check(self, now, before, *others):
        links = {path.name: path.readlink().name for path in self.at.iterdir() if path.is_symlink()}
        self.assertEqual(links, {"now": now, "before": before} if before else {"now": now})
        there = {now, *others} | ({before} if before else set())
        self.assertEqual({path.name for path in self.at.iterdir() if path.is_dir() and not path.is_symlink()}, there)
        self.assertEqual(self.shown(), there)
        for name in there:
            seed = self.seeds[name]
            said = [(self.at / name / part).read_text() for part in ("house", "hue-reader", "panel/index.html")]
            self.assertEqual(said, [f"house {seed}\n", f"hue-reader {seed}\n", f"panel {seed}\n"])

    def test_put_back_and_name_reuse(self):
        one, two = f"{1:040x}", f"{2:040x}"
        self.install(one, "one")
        self.check(one, None)
        self.install(two, "two")
        self.check(two, one)
        self.good("back")
        self.check(one, two)
        self.good("back")
        self.check(two, one)
        self.install(two, "two")
        self.refused(self.put, two, Version("other"))
        self.check(two, one)

    def test_pruning_and_back(self):
        names = [f"{n:040x}" for n in range(7)]
        for n, name in enumerate(names[:5]):
            self.install(name, f"v{n}")
        self.check(names[4], names[3], names[2])
        self.good("back")
        self.check(names[3], names[4], names[2])
        self.install(names[5], "v5")
        self.good("back")
        self.install(names[6], "v6")
        self.check(names[6], names[3], names[5], names[4])

    def test_back_without_before_and_503(self):
        self.answer = 503
        name = f"{9:040x}"
        self.install(name, "503")
        self.check(name, None)
        self.refused(self.call, "back")
