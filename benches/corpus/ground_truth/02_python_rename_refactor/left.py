def compute_discount(cart_items, promo_rate):
    subtotal = 0.0
    for item in cart_items:
        subtotal += item.price * item.qty
    discount = subtotal * promo_rate
    return max(0.0, subtotal - discount)
