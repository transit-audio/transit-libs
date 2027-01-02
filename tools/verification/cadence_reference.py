"""ADR 0027. Independent all-pairs oracle. No production dependencies."""
from fractions import Fraction as Q
from itertools import combinations
from struct import pack

MAX = 2**64 - 1


def slope(points):
    pairs = [(b-a, t-s) for (a, s), (b, t) in combinations(points, 2)]
    return sum(x*y for x, y in pairs), sum(x*x for x, _ in pairs)


def residual(points, point):
    period = Q(*slope(points))
    return sum(point[1]-t-period*(point[0]-x) for x, t in points)/len(points)


class Model:
    def __init__(self, width, floor, trigger):
        self.width, self.floor, self.trigger = width, floor, trigger
        self.points = []
        self.last = self.serial = self.candidate = self.guard = None
        self.basis = Q(500_000_000)
        self.admitted = self.stamp = self.rollbacks = 0
        self.current = self.recovering = self.latched = False
        self.span_cancelled = False

    def lost(self, now):
        return self.latched or (self.last is not None and now-self.last[1] > 24*self.basis)

    def cut(self):
        self.span_cancelled = False
        self.points.clear()
        self.current = False
        self.recovering = True
        self.candidate = None
        if self.guard is not None:
            self.guard = 0

    def advance(self, i, t):
        if self.serial is not None and i <= self.serial:
            return
        gap = self.serial is not None and i != self.serial+1
        self.serial = i
        self.span_cancelled = False
        if self.last and t < self.last[1]:
            self.rollbacks += 1
            self.candidate = None
            if self.guard is not None:
                self.guard = 0
                self.points.clear()
            return
        prev, self.last = self.last, (i, t)
        timeout = prev and t-prev[1] > self.basis*24
        if timeout:
            self.latched = True
            if not self.recovering or t-prev[1] > 12_000_000_000 or self.guard is not None:
                self.cut()
        hole = gap or (prev and prev[0]+1 != i)
        if hole:
            self.candidate = None
        active, self.current = self.current, False
        if self.points and i-prev[0] <= 255 and t-prev[1] < self.floor*(i-prev[0]):
            self.quarantine()
            return
        if self.guard is not None:
            if hole or not self.points:
                self.points.clear()
                self.guard = 0
            else:
                self.guard += 1
        self.span_cancelled = self.candidate is not None and i-self.points[0][0] > 255
        if (self.trigger and not hole and self.guard is None and
                (active or self.candidate) and len(self.points) >= 4 and
                i-self.points[0][0] <= 255):
            r, k, g, c = self.trigger
            limit = max(r, self.basis*Q(k, 65536))
            e = residual(self.points, self.last)
            if self.candidate:
                old = residual(self.points, self.candidate)
                if e*old > 0 and abs(e)-abs(old) > limit*Q(g, 65536):
                    a, b = prev[1]-self.points[-1][1], t-prev[1]
                    if Q(abs(a-b), min(a, b)) > Q(c, 65536):
                        self.quarantine()
                        return
                    self.points = self.points[-1:]
                self.points.append(self.candidate)
            elif abs(e) > limit:
                self.candidate = self.last
                return
        self.candidate = None
        self.points = [p for p in self.points[-self.width:] if i-p[0] <= 255]+[self.last]
        if len(self.points) < 2 or (self.guard is not None and self.guard < 24):
            return
        rate = Q(*slope(self.points))
        if 2_500_000 <= rate <= 500_000_000:
            self.current = True
            self.latched = self.recovering = False
            self.admitted, self.stamp, self.basis = slope(self.points), t, rate
            self.guard = None
        elif self.guard is not None:
            self.quarantine()
        elif self.recovering:
            self.points = [self.last]

    def quarantine(self):
        self.points = [self.last]
        self.candidate = None
        self.guard = 0

    def result(self, now, duration):
        # A rollback leaves the fit intact, but a query before its latest
        # accepted arrival cannot use it, even for a single nanosecond.
        usable = self.current and now >= self.last[1] and not self.lost(now)
        code = bpm = 0
        if usable:
            step = Q(40*duration, 10**6)/self.basis
            if step <= 4:
                code = round(step*2**70)
            bpm = int.from_bytes(pack(">d", float(2_500_000_000/self.basis)), "big")
        p, q = self.admitted or (0, 0)
        return (len(self.points), p, q, self.stamp, self.rollbacks, int(self.current),
                int(self.lost(now)), int(self.candidate is not None), self.guard if
                self.guard is not None else 24, code, bpm)
