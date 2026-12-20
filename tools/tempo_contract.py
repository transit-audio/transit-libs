"""Investigation only: exact musical-time oracles and segment preparation limits."""

from fractions import Fraction as F
from math import ceil, floor, gcd, inf, nextafter


def scale(hz, bpm):
    return F(hz, 16) / F(bpm)


def exact(x):
    """Floor, first at or after, nearest with signed ties away."""
    nearest = floor(abs(x) + F(1, 2))
    return floor(x), ceil(x), -nearest if x < 0 else nearest


def projected(n, d):
    assert -(1 << 127) <= n < (1 << 127) and 0 < d < (1 << 127)
    low, rest = divmod(n, d)
    return low, low + (rest != 0), low + (2 * rest > d or (2 * rest == d and n >= 0))


def certificate(start, q):
    """Encode exact half-grid membership or the open interval between neighbors."""
    cell, residual = divmod(2 * q * start.numerator, start.denominator)
    return 2 * cell + bool(residual)


def check_segment(start, tick, slope, offsets):
    p, q = slope.as_integer_ratio()
    code = certificate(start, q)
    assert p < 2**66 and q < 2**53
    for dt in offsets:
        x = start + dt * slope
        forward = projected(code + 4 * p * dt, 4 * q)
        assert forward == exact(x)
        for frame in range(floor(x) - 1, floor(x) + 2):
            y = tick + (frame - start) / slope
            inverse = projected(4 * p * tick + 4 * q * frame - code, 4 * p)
            assert inverse == exact(y)
            assert (forward[1] <= frame) == (tick + dt <= inverse[0])
            assert (inverse[1] <= tick + dt) == (frame <= forward[0])
    return len(offsets)


def audit_segments():
    # Check each affine extension independently, including the signed side.
    total = 0
    for hz in (8_000, 44_100, 48_000, 96_000, 768_000):
        for bpm in (5., nextafter(5., inf), 90., 114., 120.1, 144., 159., 165.,
                    nextafter(1000., 0.), 1000.):
            slope = scale(hz, bpm)
            q = slope.denominator
            for anchor in (F(0), F(-1, 2), F(125, 6), F(2**39) + F(1, 3),
                           F(1, 2 * q), F(1, 2 * q) + F(1, 2**180),
                           F(1, 2 * q) - F(1, 2**180)):
                total += check_segment(anchor, -11, slope,
                                       [-2**41, *range(-64, 65), 195, 960, 2**41])
    # A representative for this segment is not an exact origin for the next.
    a = scale(48_000, 144)
    b = scale(48_000, 120)
    origin = a
    proxy = F(certificate(origin, b.denominator), 4 * b.denominator)
    assert exact(origin) == exact(proxy) and origin != proxy
    assert origin + b + 2 * a == F(175, 2)
    assert exact(origin + b + 2 * a)[2] == 88
    assert exact(proxy + b + 2 * a)[2] == 87
    print("Affine queries:", total, "forward,", total * 3, "inverse")


def decimal_sweep():
    # Only exact decimal integer or half-frame crossings. The nearest binary64
    # value is the stored candidate. Compare at the very same integer tick.
    assert ceil(1201 * scale(48_000, F("120.1"))) == 30_000
    assert ceil(1201 * scale(48_000, 120.1)) == 30_001
    assert exact(7 * scale(48_000, F("67.2")))[2] == 313
    assert exact(7 * scale(48_000, 67.2))[2] == 312
    for hz in (44_100, 48_000, 96_000):
        counts = [0] * 4
        for hundredths in range(6_000, 18_001):
            bpm = F(hundredths, 100)
            decimal = scale(hz, bpm)
            stored = scale(hz, float(bpm))
            period = decimal.denominator
            # Integer crossings occur every period. An even period also
            # has one half crossing at its midpoint. The scale error has
            # constant sign and cannot reach the next rounding boundary.
            assert abs(stored - decimal) * 61_440 < F(1, 2)
            integers = 61_440 // period
            halves = (61_440 + period // 2) // period if period % 2 == 0 else 0
            counts[0] += integers
            counts[1] += integers if stored > decimal else 0
            counts[2] += halves
            counts[3] += halves if stored < decimal else 0
        print(hz, "integer, changed ceiling, half, changed nearest:", counts)


def prepare(segments, precision):
    # Each segment length contributes a lower bound and at most one open unit.
    unit = 1 << precision
    low = width = uncertain = fallbacks = 0
    origin = F(0)
    small = F(0)
    for bpm, length in segments:
        slope = scale(48_000, bpm)
        q = slope.denominator
        code = certificate(origin, q)
        if width == 0:
            guess = certificate(F(low, unit), q)
        else:
            first = 2 * q * low // unit
            last = (2 * q * (low + width) - 1) // unit
            guess = 2 * first + 1 if first == last else None
        if guess is None:
            uncertain += 1
            if small is None:
                fallbacks += 1
                guess = certificate(origin, q)  # Unbounded reference only.
            else:
                guess = certificate(small, q)
        assert guess == code
        delta = length * slope
        whole, remainder = divmod(delta * unit, 1)
        low += whole
        width += bool(remainder)
        if small is not None:
            # Conservative fit check before adding two positive fractions.
            common = gcd(small.denominator, delta.denominator)
            den = small.denominator * (delta.denominator // common)
            num = (small.numerator * (delta.denominator // common)
                   + delta.numerator * (small.denominator // common))
            small = F(num, den) if max(num, den) < 2**127 else None
        origin += delta
    assert F(low, unit) <= origin <= F(low + width, unit)
    return uncertain, fallbacks, origin.denominator.bit_length()


def audit_preparation():
    # Each pair of complementary durations sums to exactly 3000 frames.
    # Put all the first parts before their complements to stress prefix size.
    rates = [b for b in range(61, 180) if all(b % k for k in range(2, 14))]
    joined = [(b, 1) for b in rates] + [(b, b - 1) for b in rates] + [(120, 1)]
    for name, segments in (
        ("linear", [(90. + 60. * (i / 10_000), 480) for i in range(10_000)]),
        ("alternating", [(144., 1), (120., 1)] * 5000),
        ("complementary", joined),
    ):
        for precision in (64, 96):
            ambiguous, fallback, bits = prepare(segments, precision)
            print(name, precision, "ambiguous starts:", ambiguous,
                  "beyond small prefix:", fallback, "final denominator bits:", bits)
            if name == "complementary":
                assert fallback > 0 and bits == 1


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without -O to enable assertions.")
    audit_segments()
    decimal_sweep()
    audit_preparation()
