def usage(rows, window_start, window_end):
    totals = {}
    for row in rows:
        minutes = min(row["end"], window_end) - max(row["start"], window_start)
        if minutes > 0:
            machine = row["machine"]
            totals[machine] = totals.get(machine, 0) + minutes
    return totals
