import hashlib
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


class ReleaseTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.target = dict(platform="Android", os="15", arch="arm64", model="Pixel",
                           backend="Vulkan", mode="release", device="physical", artifact="a"*64,
                           required={"edit": "1"}, budgets={}, degraded=[])
        self.plan = dict(version="1", commit="b"*40, targets={"phone": self.target})
        self.proof = self.root / "proof.json"
        self.proof.write_text('{"records":1}')
        self.run1 = dict(id="first", version="1", commit="b"*40, target="phone",
                         artifact="a"*64, scenario="edit", revision="1",
                         time="2026-12-29T10:00:00Z", method="automated",
                         result="pass", evidence="proof.json",
                         sha256=hashlib.sha256(self.proof.read_bytes()).hexdigest())

    def report(self, *runs):
        for name, data in [('plan', self.plan), ('runs', runs)]:
            (self.root / name).write_text(json.dumps(data))
        digest = hashlib.sha256((self.root / 'plan').read_bytes()).hexdigest()
        (self.root / "runs").write_text(json.dumps([dict(r, plan=digest) for r in runs]))
        cmd = [sys.executable, str(Path(__file__).with_name('release.py')),
               'plan', 'runs', '--pin', digest]
        return subprocess.check_output(cmd, cwd=self.root, text=True)

    def test_proof(self):
        self.assertIn('通过', self.report(self.run1))
        self.proof.unlink()
        self.assertIn('待验', self.report(self.run1))

    def test_private_data(self):
        self.proof.write_text('{"token":"private"}')
        self.run1.update(sha256=hashlib.sha256(self.proof.read_bytes()).hexdigest())
        result = self.report(self.run1)
        self.assertIn('待验', result)
        self.assertNotIn('private', result)

    def test_scope(self):
        for override in [dict(artifact='c'*64), dict(target='other'), dict(revision='2'),
                         dict(result='skip'), dict(method='manual')]:
            self.assertIn('待验', self.report(dict(self.run1, **override)))

    def test_retest(self):
        fail = dict(self.run1, result='fail')
        retry = dict(self.run1, id='retry')
        self.assertIn('失败', self.report(fail, retry))
        self.assertIn('通过', self.report(fail, dict(retry, replaces='first')))
        self.assertIn('待验', self.report(fail, self.run1))

    def test_independent(self):
        self.plan['targets']['other'] = dict(self.target, model='other')
        report = self.report(self.run1)
        self.assertIn('通过', report)
        self.assertIn('待验', report)
        self.assertNotIn('七端完整', report)

    def test_missing_budget(self):
        self.target['required'] = {'performance': '1'}
        self.assertIn('待验', self.report(dict(self.run1, scenario='performance')))

    def test_seven_targets(self):
        targets = self.plan['targets']
        for platform in ('macOS', 'Windows', 'iOS', 'Linux', 'HarmonyOS', 'MCU'):
            targets[platform] = dict(self.target, platform=platform, firmware='1', session='X11',
                                     display='LCD', pixel='RGB565', bus='SPI')
        runs = [dict(self.run1, id=k, target=k) for k in targets]
        self.assertIn('七端完整', self.report(*runs))
        self.assertIn('七端未完成', self.report(*runs[:-1]))

    def test_unrelated_run_cannot_hide_failure(self):
        self.assertIn('失败', self.report(dict(self.run1, result='fail'),
                                       dict(self.run1, artifact='d'*64)))

    def test_degraded_only_is_not_support(self):
        self.target['degraded'] = ['edit']
        self.assertIn('待验', self.report(self.run1))

    def test_performance_evidence(self):
        from test_metrics import trace
        sample = trace()
        self.target.update(required={'performance':'1'}, budgets={'performance':sample.pop('budgets')})
        sample.pop('required')
        sample['configuration'] = 'phone'
        def report():
            self.proof.write_text(json.dumps(sample))
            return self.report(dict(self.run1, scenario='performance',
                                    sha256=hashlib.sha256(self.proof.read_bytes()).hexdigest()))
        self.assertIn('通过', report())
        sample['frames'][0]['token'] = 'private'
        self.assertIn('待验', report())
