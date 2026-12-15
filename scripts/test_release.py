"""python -m unittest discover scripts"""

import lzma
import struct
import unittest

from release import findings, nsis_payload

WORDS = {"user name": "somebody", "project path": "c:\\work\\private-project"}


def installer(payload):
    """A minimal file with the layout of a solid LZMA installer."""
    lzma1 = {"id": lzma.FILTER_LZMA1, "dict_size": 1 << 20, "lc": 3, "lp": 0, "pb": 2}
    packed = lzma.compress(payload, lzma.FORMAT_RAW, filters=[lzma1])
    head = b"\xef\xbe\xad\xdeNullsoftInst" + struct.pack("<II", 0, len(packed))
    return b"MZ" + bytes(510) + head + bytes([93]) + struct.pack("<I", 1 << 20) + packed


class Privacy(unittest.TestCase):
    def test_private_text_is_found_in_any_form(self):
        for text in (b"x C:\\Work\\Private-Project\\a.rs", b"by SOMEBODY", "by somebody".encode("utf-16-le")):
            self.assertTrue(findings(text, WORDS), text)

    def test_other_peoples_profiles_and_secrets_are_found(self):
        for text in (b"C:\\Users\\maria\\x", b"c:\\\\users\\\\maria\\\\x", b"/home/maria/x", b"/Users/maria/x", b"ghp_" + b"a" * 36):
            self.assertTrue(findings(text, WORDS), text)

    def test_neutral_paths_are_accepted(self):
        for text in (b"/findmyfile/src/lib.rs", b"/cargo/registry/src/x.rs", b"C:\\Users\\Public\\x", b"/rustc/abc/library/core"):
            self.assertEqual(findings(text, WORDS), [], text)

    def test_findings_never_repeat_the_private_value(self):
        self.assertNotIn("somebody", " ".join(findings(b"by somebody", WORDS)))

    def test_installers_are_checked_inside(self):
        hidden = b"a program " * 50 + b"C:\\Work\\private-project\\main.rs"
        file = installer(hidden)
        self.assertEqual(findings(file, WORDS), [])
        self.assertTrue(findings(nsis_payload(file), WORDS))
        self.assertIsNone(nsis_payload(b"MZ a normal program"))


if __name__ == "__main__":
    unittest.main()
