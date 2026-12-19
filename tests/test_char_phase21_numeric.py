"""Characterization tests for Phase 21 numerical compatibility helpers."""

from __future__ import annotations

import numpy as np
import pytest

from khoros_cantata.phase21_numeric import (
    compare,
    conv1d_khoros,
    corpus_available,
    inventory,
    khoros_fft,
    khoros_sine,
    run_phase21_checks,
    stats,
)


def test_fft_round_trip_unnormalized_forward_and_standard_inverse():
    x = np.arange(8, dtype=float)
    f = khoros_fft(x, [0], direction=0, scale=1)
    y = khoros_fft(f, [0], direction=1, scale=2)
    np.testing.assert_allclose(y.real, x, atol=1e-10)
    np.testing.assert_allclose(f[0], 28 + 0j)


def test_fft_scale_modes_match_documented_factors():
    x = np.arange(8, dtype=float)
    n = 8
    raw = khoros_fft(x, [0], direction=0, scale=1)
    np.testing.assert_allclose(khoros_fft(x, [0], 0, 2), raw / n)
    np.testing.assert_allclose(khoros_fft(x, [0], 0, 3), raw / np.sqrt(n))
    inv_std = np.fft.ifft(raw)
    np.testing.assert_allclose(khoros_fft(raw, [0], 1, 1), inv_std * n)
    np.testing.assert_allclose(khoros_fft(raw, [0], 1, 2), inv_std)
    np.testing.assert_allclose(khoros_fft(raw, [0], 1, 3), inv_std * np.sqrt(n))


def test_fft_center_flag_forward_then_inverse_matches_python_shift():
    """Current Python applies the center sign flip before the forward FFT and
    again after the inverse, which yields a half-length rotation of the input."""
    x = np.arange(8, dtype=float)
    f = khoros_fft(x, [0], direction=0, scale=1, center=1)
    np.testing.assert_allclose(f[0], -4 + 0j)
    np.testing.assert_allclose(f[4], 28 + 0j)
    y = khoros_fft(f, [0], direction=1, scale=2, center=1)
    np.testing.assert_allclose(y.real, np.array([4.0, 5.0, 6.0, 7.0, 0.0, 1.0, 2.0, 3.0]), atol=1e-10)


def test_fft_2d_along_selected_axes():
    x = np.arange(16, dtype=float).reshape(4, 4)
    f = khoros_fft(x, [0, 1], direction=0, scale=1)
    y = khoros_fft(f, [0, 1], direction=1, scale=2)
    np.testing.assert_allclose(y.real, x, atol=1e-10)


def test_sine_1d_and_multidim_formula():
    got = khoros_sine((8,), [1.0], [1])
    expected = np.sin(2 * np.pi * np.arange(8) / 8)
    np.testing.assert_allclose(got, expected)
    got2 = khoros_sine((4, 4), [2.0], [1, 1], phases=[0.0, 90.0])
    grids = np.indices((4, 4))
    ang = 2 * np.pi * (1 * grids[0] / 4 + 1 * grids[1] / 4) + 90.0 * np.pi / 180
    np.testing.assert_allclose(got2, 2.0 * np.sin(ang))


def test_convolution_origin_and_extended_support():
    np.testing.assert_allclose(conv1d_khoros([1, 2, 3, 4], [1, 10], w0=0, extended=False), [1, 12, 23, 34])
    np.testing.assert_allclose(conv1d_khoros([1, 2, 3, 4], [1, 10], w0=1, extended=False), [12, 23, 34, 40])
    np.testing.assert_allclose(conv1d_khoros([1, 2, 3, 4], [1, 10], w0=0, extended=True), [1, 12, 23, 34, 40])
    assert conv1d_khoros([], [1, 2], 0, False).size == 0
    empty_ext = conv1d_khoros([], [1, 2], 0, True)
    assert empty_ext.size == 1  # len(x)+len(k)-1 with empty x is 1; both empty-or handled as zeros


def test_convolution_empty_kernel_returns_zeros():
    got = conv1d_khoros([1, 2, 3], [], w0=0, extended=False)
    np.testing.assert_array_equal(got, np.zeros(3))


def test_stats_population_moments_match_numpy():
    result = stats([1, 2, 3, 4])
    x = np.array([1.0, 2.0, 3.0, 4.0])
    assert result["mean"] == 2.5
    assert result["variance"] == pytest.approx(float(x.var()))
    assert result["std"] == pytest.approx(float(x.std()))
    assert result["minimum"] == 1.0
    assert result["maximum"] == 4.0
    assert result["sum"] == 10.0
    assert result["points"] == 4


def test_compare_tolerance_and_shape_mismatch():
    ok, detail = compare([1, 2], [1, 2.000001], tol=1e-5)
    assert ok is True
    assert detail["max_abs"] == pytest.approx(1e-6)
    ok, detail = compare([1, 2], [1, 2, 3])
    assert ok is False
    assert detail["reason"] == "shape"


def test_phase21_checks_without_corpus_skip_file_backed_cases(monkeypatch):
    monkeypatch.setenv("KHOROS_SOURCE_ROOT", "/nonexistent-khoros-corpus")
    # ROOT is bound at import time; the public helper still reports availability.
    assert corpus_available("/nonexistent-khoros-corpus") is False
    summary, suites = inventory("/nonexistent-khoros-corpus")
    assert summary.suites == 0 and suites == []
    results = run_phase21_checks()
    names = {r["name"]: r["status"] for r in results}
    assert names["kgsin source-formula 3D sine"] == "PASS"
    assert names["kfft impulse conservation"] == "PASS"
    assert names["kfft 3D sinusoid peak"] == "PASS"
    assert all(s in ("PASS", "SKIP") for s in names.values())
