"""Offline cost experiment only. Requires no Rust tooling or DAW checkout."""
from fractions import Fraction as Q
from time import perf_counter

from oracle import G, phase

CAP = 98_304
SCALE = 1 << 160
# Deliberately finite trial scratch limit. Exercise its failure explicitly.
BITS = 4096


class Prefix:
    def __init__(self):
        self.lo = self.width = 0
        self.exact = Q(0)

    def add(self, duration):
        n, r = divmod(duration.numerator * SCALE, duration.denominator)
        self.lo += n
        self.width += int(r != 0)
        if self.exact is not None:
            self.exact += duration
            if self.exact.denominator.bit_length() > BITS:
                self.exact = None

    def ceiling(self):
        base, tail = divmod(self.lo, SCALE)
        if tail+self.width <= SCALE:
            return base+int(tail != 0 or self.width != 0)
        if self.exact is None:
            raise OverflowError
        return -(-self.exact//1)


def joint(a, b, v, previous, difference):
    p, q = v.as_integer_ratio()
    x, y = a.ceiling(), b.ceiling()
    # Equal ratios preserve the intercept. Rebase using integral anchor
    # differences. With large anchors the rebasing products need wide integers.
    if previous is not None and previous[0] == v:
        _, old_x, old_y, c = previous
        return c+4*(p*(x-old_x)-q*(y-old_y)), False
    z = 2*(q*(b.lo-y*SCALE)-p*(a.lo-x*SCALE))
    low = z-2*p*a.width
    high = z+2*q*b.width
    cell = low//SCALE
    certain = high <= (cell+1)*SCALE and high != low
    if a.exact is not None and b.exact is not None:
        truth = phase(q*(b.exact-y)-p*(a.exact-x))
        if certain:
            assert truth == 2*cell+1
        return truth, not certain and low != high
    if certain:
        return 2*cell+1, False
    if p == q and difference is not None:
        return phase(difference+x-y), True
    raise OverflowError


def exercise(name, count, failure=None, reuse=True, track=False):
    a, b = Prefix(), Prefix()
    start = perf_counter()
    ambiguous = 0
    previous = None
    difference = Q(0) if track else None
    left = Q(32)
    right = Q(25) if name == "offset" else Q(32)
    for i in range(count):
        if i:
            dt = (1 << 34) if i == 1 else 1
            a.add(left*dt*G)
            b.add(right*dt*G)
            if difference is not None:
                difference += (right-left)*dt*G
                if difference.denominator.bit_length() > BITS:
                    difference = None
        if name == "witness" and i:
            left = Q(125, 6) if i % 2 else Q(25)
            right = Q(25)
        elif name == "union" and i:
            if i % 2:
                left = Q(125, 6) if i % 4 == 1 else Q(25)
            else:
                right = Q(20) if i % 4 == 2 else Q(125, 6)
        elif name == "distinct" and i:
            left = Q(3000)/Q(91+i/10000)
            right = Q(3000)/Q(111+i/10000)
        elif name == "offset" and i:
            left = right = Q(3000)/Q(91+i/10000)
        elif name == "rejoin" and i:
            # Different rates, then swapped for the same duration. At
            # each third start both exact origins coincide at unit ratio.
            slope = Q(3000)/Q(91+((i-1)//3)/10000)
            left = slope if i % 3 == 1 else Q(25)
            right = slope if i % 3 == 2 else Q(25)
        try:
            ratio = right/left
            c, fallback = joint(a, b, ratio, previous, difference)
            if reuse:
                previous = ratio, a.ceiling(), b.ceiling(), c
        except OverflowError:
            assert i == failure, (name, i)
            print(name, "rejected at union index", i, "under trial scratch cap")
            return
        ambiguous += int(fallback)
        if name == "witness" and i:
            n = i-1
            expected = (1 << 39) + Q(275*(n//2)+125*(n%2), 6)
            assert a.exact == expected*G
            assert b.exact == ((1 << 39)+25*n)*G
        if name == "offset" or (name == "rejoin" and i%3==0):
            assert c == 0
    assert failure is None
    print(name, count, "rows", ambiguous, "ambiguous", round(perf_counter()-start, 3), "Python seconds")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Assertions required")
    exercise("witness", 96_002)
    exercise("union", 2*CAP-1)
    exercise("distinct", CAP)
    exercise("offset", CAP, failure=87, reuse=False)
    exercise("offset", CAP)
    exercise("rejoin", CAP, failure=261)
    exercise("rejoin", CAP, track=True)
