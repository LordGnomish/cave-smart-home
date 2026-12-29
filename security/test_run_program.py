import inspect
import sys
import unittest

from run_program import ProgramError, run_program

PYTHON = sys.executable


class RunProgram(unittest.TestCase):
    def assert_refused(self, commands, timeout=9):
        for command in commands:
            with self.subTest(command=command, timeout=timeout), self.assertRaises(ValueError):
                run_program(command, timeout=timeout)

    def test_program_without_its_full_path_is_refused(self):
        self.assert_refused(([], ["git", "--version"], ["./git", "--version"]))

    def test_command_that_is_not_a_list_of_texts_is_refused(self):
        self.assert_refused((PYTHON, (PYTHON, "--version"), [PYTHON, 1], [None]))

    def test_shell_is_refused(self):
        self.assert_refused([name, "-c", "true"] for name in ("/bin/sh", "/bin/bash", "/bin/dash", "/bin/zsh"))
        self.assertNotIn("shell", inspect.signature(run_program).parameters)

    def test_no_shell_reads_the_arguments(self):
        text = "$HOME; echo two"
        result = run_program([PYTHON, "-c", "import sys; print(sys.argv[1])", text],
                             timeout=9, text=True, capture_output=True)
        self.assertEqual(result.stdout, text + "\n")

    def test_command_without_a_time_limit_is_refused(self):
        for timeout in (None, 0, -1, True, "9", float("inf"), float("nan")):
            self.assert_refused(([PYTHON, "--version"],), timeout)
        with self.assertRaises(TypeError):
            run_program([PYTHON, "--version"])

    def test_program_that_takes_too_long_is_stopped(self):
        with self.assertRaises(ProgramError):
            run_program([PYTHON, "-c", "import time; time.sleep(9)"], timeout=0.2)

    def test_options_reach_the_program(self):
        code = "import os, sys; print(sys.stdin.read(), os.getcwd()); sys.exit(3)"
        options = {"timeout": 9, "input": "hello", "text": True, "capture_output": True, "cwd": "/"}
        result = run_program([PYTHON, "-c", code], **options)
        self.assertEqual((result.returncode, result.stdout), (3, "hello /\n"))
        with self.assertRaises(ProgramError):
            run_program([PYTHON, "-c", code], check=True, **options)
