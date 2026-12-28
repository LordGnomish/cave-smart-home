import unittest
from zehnder_reference import decode_snapshot, project_snapshot
def base():
    return dict(schema_version=1, synthetic=True, captured_s=100, as_of_s=105, ttl_s=10, field=None)
def raw(value=55, **changes):
    m=dict(gateway="ComfoConnect PRO",device_family="ComfoAirQ/Flex",table="input registers",address=13,name="Room humidity",access="R",type="byte",unit="%",value=value)
    m.update(changes)
    return dict(base(),room_humidity=m)
class HumidityProjectionTests(unittest.TestCase):
    def assert_value(self,s,q,v):
        self.assertEqual(decode_snapshot(s)["room_humidity"]["value"],v)
        obs=project_snapshot(s)["room_humidity"]
        self.assertEqual((obs["quality"],obs["value"]),(q,v))
        self.assertEqual((obs["unit"],obs["address"],obs["access"],obs["type"]),("%",13,"R","byte"))
    def test_absence_legacy(self):
        self.assertNotIn("room_humidity",project_snapshot(base()))
    def test_explicit_none(self):self.assert_value(dict(base(),room_humidity=None),"unavailable",None)
    def test_nominal(self):self.assert_value(raw(),"fresh",55)
    def test_zero(self):self.assert_value(raw(0),"fresh",0)
    def test_hundred(self):self.assert_value(raw(100),"fresh",100)
    def test_over(self):self.assert_value(raw(101),"unavailable",None)
    def test_negative(self):self.assert_value(raw(-1),"unavailable",None)
    def test_bool(self):self.assert_value(raw(True),"unsupported",None)
    def test_float(self):self.assert_value(raw(55.0),"unsupported",None)
    def test_str(self):self.assert_value(raw("55"),"unsupported",None)
    def test_missing_value(self):
        s=raw();del s["room_humidity"]["value"];self.assert_value(s,"unavailable",None)
    def test_stale(self):self.assert_value(dict(raw(),as_of_s=110),"stale",None)
    def test_invalid_stale(self):
        s=dict(raw(101),as_of_s=110)
        self.assertEqual(decode_snapshot(s)["room_humidity"]["quality"],"invalid")
        self.assert_value(s,"unavailable",None)
    def test_wrong_address(self):self.assert_value(raw(address=14),"unsupported",None)
    def test_wrong_unit(self):self.assert_value(raw(unit="ppm"),"unsupported",None)
    def test_wrong_type(self):self.assert_value(raw(type="ushort"),"unsupported",None)
    def test_wrong_gateway(self):self.assert_value(raw(gateway="ComfoConnect LAN C"),"unsupported",None)
    def test_wrong_access(self):self.assert_value(raw(access="RW"),"unsupported",None)
    def test_wrong_family(self):self.assert_value(raw(device_family="Classic"),"unsupported",None)
    def test_extra_key(self):
        with self.assertRaises(ValueError):project_snapshot(raw(55,token="fictional"))
    def test_missing_metadata(self):
        s=raw();del s["room_humidity"]["unit"]
        with self.assertRaises(ValueError):project_snapshot(s)
    def test_future(self):
        with self.assertRaises(ValueError):project_snapshot(dict(raw(),captured_s=106))
    def test_nonfixture(self):
        with self.assertRaises(ValueError):project_snapshot(dict(raw(),synthetic=False))
