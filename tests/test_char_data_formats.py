"""Characterization tests for KDMS, VIFF, KDBM, CMS, and UIS/KForms."""

from __future__ import annotations

import numpy as np
import pytest

from khoros_cantata.cms import PROG_TYPES, read_cms, read_toolbox_db, write_cms
from khoros_cantata.kdbm_compat import (
    KDBM,
    KDOUBLE,
    KINT,
    KSTRING,
    MAGIC,
    decode_typed,
    encode_typed,
    khash,
)
from khoros_cantata.kdms_object import KDMSObject, KDMSRegistry
from khoros_cantata.kforms_compat import parse_file, parse_uis
from khoros_cantata.viff import COOKIE, VERSION, ViffObject, read_viff, viff_to_kdms, write_viff


def test_khash_is_deterministic_for_nul_terminated_keys():
    assert khash(b"Version\0") == 935102333
    assert khash(b"x\0") == 255986347
    assert khash(b"Version\0") == khash(b"Version\0")


def test_typed_int_and_string_round_trip():
    raw = encode_typed([1, 2, 3], KINT, "<")
    assert decode_typed(raw, 1, 3, KINT, "<").tolist() == [1, 2, 3]
    raw_s = encode_typed(["ab", "c"], KSTRING, "<")
    assert decode_typed(raw_s, 2, 1, KSTRING, "<") == ["ab", "c"]


def test_kdbm_write_and_read_round_trip(tmp_path):
    path = tmp_path / "db"
    db = KDBM.write_records(
        path,
        [("Version", b"2.0b\0"), ("ViffMagicCookie", b"ThisIsAViff\0"), ("hello", b"world\0")],
    )
    assert db.header.header_magic == MAGIC
    assert db.header.machine_code == 8
    assert db.get("Version") == b"2.0b\0"
    assert db.get("hello") == b"world\0"
    assert db.get("missing") is None
    keys = sorted(db.as_dict())
    assert keys == ["Version", "ViffMagicCookie", "hello"]


def test_kdbm_rejects_duplicate_keys(tmp_path):
    path = tmp_path / "dup"
    with pytest.raises(Exception, match="duplicate"):
        KDBM.write_records(path, [("a", b"1"), ("a", b"2")])


def test_kdbm_rejects_truncated_file(tmp_path):
    path = tmp_path / "tiny"
    path.write_bytes(b"short")
    with pytest.raises(Exception, match="too small"):
        KDBM.open(path)


def test_viff_write_read_and_kdms_materialize(tmp_path):
    obj = ViffObject()
    seg = obj.segment("value")
    seg.data = np.arange(6, dtype=np.float64).reshape(2, 3)
    seg.size = (2, 3)
    seg.dimension = 2
    seg.datatype = KDOUBLE
    path = tmp_path / "t.viff"
    write_viff(path, obj)
    got = read_viff(path)
    assert got.version == VERSION
    assert got.cookie == COOKIE
    assert got.segments["value"].size == (2, 3)
    assert got.segments["value"].datatype == KDOUBLE
    np.testing.assert_array_equal(got.segments["value"].data, np.arange(6).reshape(2, 3))
    kd = viff_to_kdms(got)
    assert kd.format == "viff"
    assert kd.get_attribute("value", "size").tolist() == [2, 3]
    np.testing.assert_array_equal(kd.get_data("value"), np.arange(6.0).reshape(2, 3))


def test_viff_rejects_non_viff_database(tmp_path):
    path = tmp_path / "notviff"
    KDBM.write_records(path, [("hello", b"world\0")])
    with pytest.raises(Exception):
        read_viff(path)


def test_cms_toolbox_records(tmp_path):
    path = tmp_path / "cms"
    write_cms(path, {"TB_NAME": "DATAMANIP", "SOFTWARE_OBJECTS": "kabs:kroutine\nkadd:kroutine\n"})
    attrs = read_cms(path)
    assert attrs["TB_NAME"] == "DATAMANIP"
    tb = read_toolbox_db(path)
    assert tb.name == "DATAMANIP"
    assert [(o.name, o.object_type) for o in tb.software_objects] == [
        ("kabs", "kroutine"),
        ("kadd", "kroutine"),
    ]
    assert tb.object("kabs").name == "kabs"
    assert tb.object("missing") is None
    assert PROG_TYPES["kroutine"] == 1


def test_kdms_create_resize_put_get_and_reference_shares_physical():
    o = KDMSObject(name="n", fmt="viff")
    assert o.create_segment("value") is True
    assert o.create_segment("value") is False
    o.set_attribute("value", "size", [2, 2])
    assert o.get_attribute("value", "dimension") == 2
    assert o.get_attribute("value", "size").tolist() == [2, 2]
    o.put_data("value", np.arange(4).reshape(2, 2))
    np.testing.assert_array_equal(o.get_data("value"), np.arange(4).reshape(2, 2))
    ref = o.reference()
    assert ref.segments["value"].physical is o.segments["value"].physical
    ref.segments["value"].data[0, 0] = 99
    assert o.segments["value"].data[0, 0] == 99
    o.set_attribute("value", "size", [3, 3])
    assert o.segments["value"].data.shape == (3, 3)
    assert o.segments["value"].data[0, 0] == 99
    assert o.segments["value"].data[2, 2] == 0


def test_kdms_lock_drops_nonpermanent_segments():
    o = KDMSObject()
    o.create_segment("tmp")
    o.set_attribute("tmp", "size", [2])
    o.set_attribute("tmp", "permanence", False)
    o.create_segment("keep")
    o.set_attribute("keep", "size", [2])
    o.set_attribute("keep", "permanence", True)
    o.lock()
    assert list(o.segments) == ["keep"]
    assert o.segments["keep"].locked is True


def test_kdms_rename_copy_and_builtin_attribute_protection():
    src = KDMSObject(name="src")
    src.create_segment("value")
    src.set_attribute("value", "size", [2])
    src.put_data("value", [1, 2])
    src.set_attribute("value", "units", "V")
    dst = KDMSObject(name="dst")
    assert dst.copy_object(src) is True
    np.testing.assert_array_equal(dst.get_data("value"), [1, 2])
    assert dst.get_attribute("value", "units") == "V"
    assert dst.rename_segment("value", "sig") is True
    assert dst.query_segment("sig") is True
    assert dst.destroy_attribute(None, "name") is False
    dst.set_attribute(None, "comment", "c")
    assert dst.destroy_attribute(None, "comment") is True


def test_kdms_registry_define_segment_and_attribute():
    reg = KDMSRegistry()
    assert reg.define_segment("custom") is True
    assert reg.define_segment("custom") is False
    assert reg.undefine_segment("custom") is True
    assert reg.define_attribute("value", "units", 1, (1,), str) is True
    assert reg.define_attribute("value", "units", 1, (1,), str) is False


def test_uis_minimal_form_and_tree():
    doc = parse_uis("-F 1 0 0 1 1 0 0 0 0 0 0 0\n-E")
    assert doc.records
    assert doc.records[0].kind == "startform"
    assert doc.roots[0].kind == "startform"
    assert doc.selections() == []


def test_uis_integer_selection_and_property_schema():
    text = (
        "-F 1 1 1 0x0+0+0 0x0+0+0 form formvar\n"
        "-i 1 1 0 0 0 0x0+0+0 0 10 3 0 0 title desc count lit\n"
        "-E\n"
    )
    doc = parse_uis(text)
    sels = doc.selections()
    assert len(sels) == 1
    assert sels[0].kind == "integer"
    assert sels[0].variable == "count"
    schema = doc.property_schema()
    assert schema[0]["variable"] == "count"
    assert schema[0]["default"] == 3


def test_uis_strict_errors():
    with pytest.raises(ValueError, match="unmatched"):
        parse_uis("-E")
    with pytest.raises(ValueError, match="unterminated"):
        parse_uis("-F 1 0 0 1 1 0 0 0")


def test_uis_parse_file(tmp_path):
    path = tmp_path / "pane.pane"
    path.write_text("-F 1 0 0 1 1 0 0 0 0 0 0 0\n-E\n")
    doc = parse_file(path)
    assert doc.path == str(path)
    assert doc.records[0].kind == "startform"


def test_uis_consolidate_args_strips_known_options():
    text = (
        "-F 1 1 1 0x0+0+0 0x0+0+0 form formvar\n"
        "-i 1 1 0 0 0 0x0+0+0 0 10 3 0 0 title desc count lit\n"
        "-E\n"
    )
    doc = parse_uis(text)
    leftover = doc.consolidate_args(["prog", "-count", "4", "-unknown", "x"])
    assert leftover == ["prog", "-unknown", "x"]
