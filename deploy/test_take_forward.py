"""The way forward of house_release.py take: which commits may come, and in which order."""
from deploy.release_trial import Trial
from deploy.release_trial import Version

NOT_AFTER = "this commit does not come after the last one that was here"


class TakeForward(Trial):
    def setUp(self):
        super().setUp()
        self.version = Version()

    def comes(self, *commits):
        done = self.take(self.version.parts(*commits))
        self.assertEqual(done.code, 0, done.says)

    def refused(self, *commits):
        before = self.state()
        done = self.take(self.version.parts(*commits))
        self.assertEqual(done.code, 1, done.says)
        self.assertIn(NOT_AFTER, done.says)
        self.assertEqual(self.state(), before)

    def test_comes_forward(self):
        first, h1 = self.version.commit([], "first")
        second, h2 = self.version.commit([h1], "second")
        fourth, h4 = self.version.commit([h2], "fourth that never came here")
        third, h3 = self.version.commit([h4], "third")
        self.comes(first)
        self.comes(second, first)
        self.comes(third, fourth, second)
        self.assertIn(h3, self.shown())
        self.assertEqual(self.taken(), [h1, h2, h3])

    def test_refused(self):
        first, h1 = self.version.commit([], "first")
        second, h2 = self.version.commit([h1], "second")
        self.comes(first)
        self.comes(second, first)
        root, other = self.version.commit([], "root of another line")
        older, _ = self.version.commit([other], "older one that never came here")
        sibling, _ = self.version.commit([h1], "same parent as the one that runs")
        merge, _ = self.version.commit([h1, h2], "second parent is the last one here")
        message, _ = self.version.commit([], "no parent of its own\nparent " + h2)
        _, h4 = self.version.commit([h2], "fourth")
        gap, _ = self.version.commit([h4], "third whose parent is missing here")
        extra, _ = self.version.commit([h2], "one too much at the end")
        cases = {
            "the same one alone": [second],
            "the same one once more": [second, first],
            "an older one that never came here": [older, root],
            "the same parent as the one that runs": [sibling, first],
            "the last one is only its second parent": [merge, second],
            "a parent in the message only": [message, second],
            "one is missing in the chain": [gap, second],
            "one too much at the end": [extra, second, first],
        }
        for name, commits in cases.items():
            with self.subTest(case=name):
                self.refused(*commits)

    def test_the_first_one_comes_alone(self):
        first, h1 = self.version.commit([], "first")
        second, _ = self.version.commit([h1], "second")
        self.refused(second, first)

    def test_after_back(self):
        first, h1 = self.version.commit([], "first")
        second, h2 = self.version.commit([h1], "second")
        self.comes(first)
        self.comes(second, first)
        self.good("back")
        sibling, _ = self.version.commit([h1], "sibling")
        self.refused(sibling, first)
        third, h3 = self.version.commit([h2], "third")
        self.comes(third, second)
        self.assertIn(h3, self.shown())
        self.assertEqual(self.taken(), [h1, h2, h3])

    def test_without_sign_of_life(self):
        """Nobody answers, and the version of before neither. The note stays, and the next `take` goes back first."""
        first, h1 = self.version.commit([], "first")
        second, h2 = self.version.commit([h1], "second")
        self.comes(first)
        before = self.versions_only()
        self.answer = 500
        done = self.take(self.version.parts(second, first))
        self.assertEqual((done.code, self.note()), (1, True), done.says)
        self.assertEqual({path: what for path, what in self.versions_only().items() if h2 not in path}, before)
        self.answer = 401
        self.comes(second, first)
        self.assertEqual((self.taken(), self.note()), ([h1, h2], False))
