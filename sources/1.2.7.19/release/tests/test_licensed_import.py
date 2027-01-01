
"""Offline regression for user-local import; uses only synthetic PE-like fixtures."""
import concurrent.futures
import importlib.util
import pathlib
import sys
import tempfile
import threading
import unittest
sys.dont_write_bytecode=True
spec=importlib.util.spec_from_file_location("vi_installer",pathlib.Path(__file__).resolve().parents[1]/"VI-Install-Mods.py")
installer=importlib.util.module_from_spec(spec)
spec.loader.exec_module(installer)

class LicensedImportTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory(prefix="vi-licensed-import-test-")
        self.root=pathlib.Path(self.temp.name)
        self.target=self.root/"target"
        self.target.mkdir()
        self.inputs=[]
        for n,value in (("one",b"A"),("two",b"B")):
            d=self.root/n;d.mkdir()
            p=d/"fa_persian.asi";p.write_bytes(b"MZ"+value*8192)
            self.inputs.append(p)
        self.dest=self.target/"bin/VI-Mods/library/211/plugins/fa_persian.asi"
        self.record=self.dest.parent.parent/"fa_persian.sha256"
        self.lock=self.target/"vi-mod-install.lock"
    def tearDown(self):
        self.temp.cleanup()
    def check_integrity(self,p):
        self.assertEqual(self.dest.read_bytes(),p.read_bytes())
        self.assertEqual(self.record.read_text().strip(),installer.filehash(p))
        self.assertFalse(self.lock.exists())
        self.assertFalse(list(self.dest.parent.glob("*.importing")))
        self.assertFalse(list(self.record.parent.glob("*.tmp")))
    def test_import_idempotent(self):
        installer.import_licensed_persian(self.target,self.inputs[0])
        installer.import_licensed_persian(self.target,self.inputs[0])
        self.check_integrity(self.inputs[0])
    def test_different_source_refused(self):
        installer.import_licensed_persian(self.target,self.inputs[0])
        with self.assertRaises(ValueError):
            installer.import_licensed_persian(self.target,self.inputs[1])
        self.check_integrity(self.inputs[0])
    def test_interrupted_integrity_record_can_be_repaired_only_by_exact_file(self):
        installer.import_licensed_persian(self.target,self.inputs[0])
        self.record.write_text("truncated")
        with self.assertRaises(ValueError):
            installer.import_licensed_persian(self.target,self.inputs[1])
        installer.import_licensed_persian(self.target,self.inputs[0])
        self.check_integrity(self.inputs[0])
    def test_lock_serializes_two_different_imports(self):
        entered=threading.Event();release=threading.Event();real=installer.filehash
        def blocked_hash(p):
            if p==self.inputs[0] and not entered.is_set():
                entered.set()
                if not release.wait(10):raise RuntimeError("fixture timeout")
            return real(p)
        installer.filehash=blocked_hash
        try:
            with concurrent.futures.ThreadPoolExecutor(max_workers=2) as ex:
                first=ex.submit(installer.import_licensed_persian,self.target,self.inputs[0])
                try:
                    self.assertTrue(entered.wait(10))
                    with self.assertRaisesRegex(RuntimeError,"Another mod"):
                        installer.import_licensed_persian(self.target,self.inputs[1])
                finally:release.set()
                first.result(15)
        finally:installer.filehash=real
        self.check_integrity(self.inputs[0])
    def test_obeys_shared_existing_install_lock(self):
        self.lock.mkdir()
        with self.assertRaises(RuntimeError):
            installer.import_licensed_persian(self.target,self.inputs[0])
        self.assertTrue(self.lock.is_dir())
        self.assertFalse(self.dest.exists())
    def test_invalid_file_refused(self):
        self.inputs[0].write_bytes(b"bad")
        with self.assertRaises(ValueError):
            installer.import_licensed_persian(self.target,self.inputs[0])
        self.assertFalse(self.dest.exists())
        self.assertFalse(self.lock.exists())

if __name__=="__main__":unittest.main(verbosity=2)
