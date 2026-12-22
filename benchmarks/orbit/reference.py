"""Offline T01 Cartesian references. Run from the project root with Python 3."""

from decimal import Decimal as D, getcontext, localcontext


def scenes():
    # Scene v2. Round the launch speed once, then use that exact binary64
    # value for both the conic classification and the stress query time.
    yield "circle", 1, 1, 1, [1.375, 6.5], float(10_000 * tau() + D("0.375"))
    yield "barker", 1, 2, 1, [1.375, 12], None
    mu, rp = 398600441800000, 7000000
    for label, e in [
        ("e04", D("0.4")),
        ("e099", D("0.99")),
        ("near_ellipse", 1 - D(2) ** -20),
        ("near_hyperbola", 1 + D(2) ** -20),
        ("e15", D("1.5")),
    ]:
        vp = float((mu * (1 + e) / rp).sqrt())
        stress = None
        times = [900, 7200]
        if label in ("e04", "e099"):
            a = rp / (2 - rp * D(vp) ** 2 / mu)
            period = tau() * (a**3 / mu).sqrt()
            times.append(float(period * D("3.375")))
            stress = float(10_000 * period + 120)
        elif label.startswith("near_"):
            # Just beyond |z| = 1e-4, where direct trigonometric
            # evaluation used to lose millimetres to cancellation.
            times.append(191800 if label == "near_ellipse" else 207800)
            stress = 1e9
        yield label, mu, rp, vp, times, stress


def tau():
    # 144 digits, beyond the 128-digit bracket check.
    return 2 * D("3.141592653589793238462643383279502884197169399375105820974944592307816406286"
                 "208998628034825342117067982148086513282306647093844609550582231725354")


def sin_cos(x):
    # Elliptic and circular arguments have already been reduced to one turn.
    s, c = x, D(1)
    ds, dc = s, c
    for n in range(2, 500, 2):
        ds *= -x * x / (n * (n + 1))
        dc *= -x * x / (n * (n - 1))
        if s + ds == s and c + dc == c:
            return s, c
        s, c = s + ds, c + dc
    raise ArithmeticError("sine/cosine series did not converge")


def bracket(residual):
    # Each anomaly has a strictly increasing time law on the positive axis.
    lo, hi = D(0), D(1)
    while residual(hi) < 0:
        hi *= 2
    width = D(10) ** (14 - getcontext().prec)
    while hi - lo > width:
        mid = (lo + hi) / 2
        if residual(mid) < 0:
            lo = mid
        else:
            hi = mid
    assert residual(lo) <= 0 <= residual(hi)
    return lo, hi


def evaluate(mu, rp, vp, dt):
    e = rp * vp**2 / mu - 1
    if not dt:
        return (rp, 0, 0, vp), (0, 0)
    if not e:
        assert mu == rp == vp == 1
        s, c = sin_cos(dt % tau())
        return (c, s, -s, c), (0, 0)
    if e == 1:
        # Barker's equation in the tangent of half the true anomaly.
        scale = (2 * rp**3 / mu).sqrt()
        bounds = bracket(lambda d: scale * (d + d**3 / 3) - dt)
        d = sum(bounds) / 2
        speed = 2 * rp / (scale * (1 + d*d))
        return (rp * (1 - d*d), 2 * rp * d, -speed * d, speed), bounds

    a = rp / abs(1 - e)
    b = a * abs(1 - e**2).sqrt()
    n = (mu / a**3).sqrt()
    if e < 1:
        mean = (n * dt) % tau()
        bounds = bracket(lambda u: u - e * sin_cos(u)[0] - mean)
        s, c = sin_cos(sum(bounds) / 2)
        rate = n / (1 - e * c)
        x = a * (c - e)
    else:
        bounds = bracket(lambda u: e * (u.exp() - (-u).exp()) / 2 - u - n * dt)
        u = sum(bounds) / 2
        s, c = (u.exp() - (-u).exp()) / 2, (u.exp() + (-u).exp()) / 2
        rate = n / (e * c - 1)
        x = a * (e - c)
    return (x, b * s, -a * s * rate, b * c * rate), bounds


def checked_state(mu, rp, vp, dt):
    with localcontext() as ctx:
        ctx.prec = 96
        coarse, (lo, hi) = evaluate(mu, rp, vp, dt)
        ctx.prec = 128
        fine, (left, right) = evaluate(mu, rp, vp, dt)
        assert lo <= left <= right <= hi
        assert tuple(map(float, coarse)) == tuple(map(float, fine))
        x, y, vx, vy = fine
        assert abs(x * vy - y * vx - rp * vp) < D("1e-90")
        energy = (vx**2 + vy**2) / 2 - mu / (x*x + y*y).sqrt()
        assert abs(energy - (vp**2 / 2 - mu / rp)) < D("1e-90")
        return tuple(map(float, fine))


if __name__ == "__main__":
    getcontext().prec = 128
    print("case,mu,rp,vp,dt,x,y,vx,vy")
    for label, mu, rp, vp, times, stress in scenes():
        for dt in [0, *times] + ([stress] if stress else []):
            case = label + ("_stress" if dt == stress else "")
            x, y, vx, vy = checked_state(D(mu), D(rp), D(vp), D(dt))
            print(case, mu, rp, vp, dt, x, y, vx, vy, sep=",")
            if dt:
                print(case, mu, rp, vp, -dt, x, -y, -vx, vy, sep=",")
