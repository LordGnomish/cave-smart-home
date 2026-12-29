"""The one place where tests and helper scripts start a program.

This is no sandbox. It keeps mistakes away, not somebody who means harm: the program may be any one on
the machine, and it gets the environment as it is. Never give it anything that a person outside, a model,
a device or a file from somewhere else has said.
"""
import contextlib
import os
import subprocess

# A program that fails with check=True, or that takes too long, raises this error.
ProgramError = subprocess.SubprocessError
SHELLS = {"sh", "bash", "dash", "zsh"}


def check_command(command):
    """A command is a list of texts and starts with the full path of the program."""
    if type(command) is not list or not all(type(part) is str for part in command):
        raise ValueError("a command is a list of texts")
    if not command or not os.path.isabs(command[0]):
        raise ValueError("a command starts with the full path of a program")
    if os.path.basename(command[0]) in SHELLS:
        raise ValueError("a command does not go through a shell")


def run_program(command, *, timeout, input=None, text=False, capture_output=False, check=False, cwd=None):
    """Start one program, wait for its end and return the result.

    The timeout is in seconds. The other options are those of subprocess.run.
    """
    check_command(command)
    if type(timeout) not in (int, float) or not 0 < timeout < float("inf"):
        raise ValueError("a program has a time limit")
    return subprocess.run(command, timeout=timeout, input=input, text=text,
                          capture_output=capture_output, check=check, cwd=cwd)


@contextlib.contextmanager
def running_program(command):
    """Start one program that goes on by itself, and hand out its process. At the end of the block it is killed.

    It gets no input, and its output is thrown away. Somebody has to read its standard error, which comes as
    bytes: a program that has said a lot there stops until it is read.
    """
    check_command(command)
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                          stderr=subprocess.PIPE) as process:
        try:
            yield process
        finally:
            process.kill()
