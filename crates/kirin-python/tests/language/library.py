def tokens(size):
    """Create `size` tokens."""
    return [new() for _ in range(size)]


def paint_twice(coats, token):
    """Paint the token red and then blue."""
    red(coats, token)
    blue(coats, token)


def endless(token):
    endless(token)


def recount(token):
    while flip():
        red(1, token)
    return count(new())
