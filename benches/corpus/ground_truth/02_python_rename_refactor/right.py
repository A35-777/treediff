def calculate_rebate(order_lines, coupon_ratio):
    gross_amount = 0.0
    for line in order_lines:
        gross_amount += line.price * line.qty
    rebate = gross_amount * coupon_ratio
    return max(0.0, gross_amount - rebate)
