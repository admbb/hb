use super::{
    expr::Tree,
    geometry::Path,
    P,
};
use std::f64::consts::PI;

fn num(v: f64) -> Tree {
    Tree::Num(v)
}
fn add(a: Tree, b: Tree) -> Tree {
    Tree::Op(b'+', Box::new(a), Box::new(b))
}
fn sub(a: Tree, b: Tree) -> Tree {
    Tree::Op(b'-', Box::new(a), Box::new(b))
}
fn mul(a: Tree, b: Tree) -> Tree {
    Tree::Op(b'*', Box::new(a), Box::new(b))
}
fn div(a: Tree, b: Tree) -> Tree {
    Tree::Op(b'/', Box::new(a), Box::new(b))
}
fn pow(a: Tree, b: Tree) -> Tree {
    Tree::Op(b'^', Box::new(a), Box::new(b))
}
fn neg(a: Tree) -> Tree {
    Tree::Call("-".into(), vec![a])
}
fn call1(name: &str, a: Tree) -> Tree {
    Tree::Call(name.into(), vec![a])
}

fn contains_x(t: &Tree) -> bool {
    match t {
        Tree::VarX => true,
        Tree::Num(_) | Tree::VarY | Tree::Param(_) | Tree::Geo(_) => false,
        Tree::Op(_, a, b) => contains_x(a) || contains_x(b),
        Tree::Call(_, v) | Tree::Compare(_, v) => v.iter().any(contains_x),
        Tree::Ref(_, arg, _) => contains_x(arg),
    }
}

fn subst_x(t: &Tree, replacement: &Tree) -> Tree {
    match t {
        Tree::VarX => replacement.clone(),
        Tree::Op(op, a, b) => Tree::Op(
            *op,
            Box::new(subst_x(a, replacement)),
            Box::new(subst_x(b, replacement)),
        ),
        Tree::Call(name, args) => Tree::Call(
            name.clone(),
            args.iter().map(|a| subst_x(a, replacement)).collect(),
        ),
        Tree::Compare(ops, args) => Tree::Compare(
            ops.clone(),
            args.iter().map(|a| subst_x(a, replacement)).collect(),
        ),
        Tree::Ref(inner, arg, k) => Tree::Ref(
            inner.clone(),
            Box::new(subst_x(arg, replacement)),
            *k,
        ),
        other => other.clone(),
    }
}

const MAX_NODES: usize = 4096;
const MAX_DEPTH: usize = 96;

// Count an expanded tree, including shared references. With replacement set,
// preflight substitution before cloning the argument for every occurrence of x.
fn measure(t: &Tree, replacement: Option<&Tree>, depth: usize, left: &mut usize) -> Option<()> {
    if depth > MAX_DEPTH { return None; }
    *left = left.checked_sub(1)?;
    match t {
        Tree::VarX => if let Some(arg) = replacement { measure(arg, None, depth + 1, left)?; },
        Tree::Op(_, a, b) => {
            measure(a, replacement, depth + 1, left)?;
            measure(b, replacement, depth + 1, left)?;
        }
        Tree::Ref(inner, arg, _) => {
            measure(inner, None, depth + 1, left)?;
            measure(arg, replacement, depth + 1, left)?;
        }
        Tree::Call(_, args) | Tree::Compare(_, args) => {
            for arg in args { measure(arg, replacement, depth + 1, left)?; }
        }
        _ => {}
    }
    Some(())
}

fn bounded(t: &Tree, replacement: Option<&Tree>) -> Option<usize> {
    let mut left = MAX_NODES;
    measure(t, replacement, 0, &mut left)?;
    Some(MAX_NODES - left)
}

pub(super) fn differentiate(t: &Tree, deg: bool) -> Option<Tree> {
    // Also bound total work for nested references whose intermediate results
    // simplify to a much smaller tree.
    let mut work = MAX_NODES * 32;
    derive_tree(t, deg, &mut work)
}

fn derive_tree(t: &Tree, deg: bool, work: &mut usize) -> Option<Tree> {
    *work = work.checked_sub(bounded(t, None)?)?;
    if !contains_x(t) {
        return Some(num(0.));
    }
    let k_trig = || if deg { num(PI / 180.) } else { num(1.) };
    let k_inv = || if deg { num(180. / PI) } else { num(1.) };
    let res = match t {
        Tree::VarX => num(1.),
        Tree::Num(_) | Tree::VarY | Tree::Param(_) | Tree::Geo(_) => num(0.),
        Tree::Op(b'+', a, b) => add(derive_tree(a, deg, work)?, derive_tree(b, deg, work)?),
        Tree::Op(b'-', a, b) => sub(derive_tree(a, deg, work)?, derive_tree(b, deg, work)?),
        Tree::Op(b'*', a, b) => {
            let da = derive_tree(a, deg, work)?;
            let db = derive_tree(b, deg, work)?;
            add(mul(da, (**b).clone()), mul((**a).clone(), db))
        }
        Tree::Op(b'/', a, b) => {
            let da = derive_tree(a, deg, work)?;
            let db = derive_tree(b, deg, work)?;
            div(
                sub(mul(da, (**b).clone()), mul((**a).clone(), db)),
                pow((**b).clone(), num(2.)),
            )
        }
        Tree::Op(b'^', a, b) => {
            let base_has_x = contains_x(a);
            let exp_has_x = contains_x(b);
            match (base_has_x, exp_has_x) {
                (false, false) => num(0.),
                (true, false) => {
                    if is_exact_num(b, 0.) {
                        num(0.)
                    } else if is_exact_num(b, 1.) {
                        derive_tree(a, deg, work)?
                    } else {
                        let da = derive_tree(a, deg, work)?;
                        mul(
                            mul((**b).clone(), pow((**a).clone(), sub((**b).clone(), num(1.)))),
                            da,
                        )
                    }
                }
                (false, true) => {
                    let db = derive_tree(b, deg, work)?;
                    mul(
                        mul(pow((**a).clone(), (**b).clone()), call1("ln", (**a).clone())),
                        db,
                    )
                }
                (true, true) => {
                    let da = derive_tree(a, deg, work)?;
                    let db = derive_tree(b, deg, work)?;
                    mul(
                        t.clone(),
                        add(
                            mul(db, call1("ln", (**a).clone())),
                            mul((**b).clone(), div(da, (**a).clone())),
                        ),
                    )
                }
            }
        }
        Tree::Ref(inner, arg, order) => {
            let mut d = derive_tree(inner, deg, work)?;
            for _ in 0..*order {
                d = derive_tree(&d, deg, work)?;
            }
            bounded(&d, Some(arg))?;
            let d_sub = subst_x(&d, arg);
            let d_arg = derive_tree(arg, deg, work)?;
            mul(d_sub, d_arg)
        }
        Tree::Call(name, args) => {
            if args.is_empty() {
                return None;
            }
            let u = &args[0];
            match name.as_str() {
                "-" if args.len() == 1 => neg(derive_tree(u, deg, work)?),
                "deg" if args.len() == 1 => {
                    let du = derive_tree(u, deg, work)?;
                    if deg {
                        du
                    } else {
                        mul(num(PI / 180.), du)
                    }
                }
                "sin" if args.len() == 1 => {
                    let du = derive_tree(u, deg, work)?;
                    mul(mul(k_trig(), call1("cos", u.clone())), du)
                }
                "cos" if args.len() == 1 => {
                    let du = derive_tree(u, deg, work)?;
                    mul(mul(neg(k_trig()), call1("sin", u.clone())), du)
                }
                "tan" if args.len() == 1 => {
                    let du = derive_tree(u, deg, work)?;
                    mul(div(k_trig(), pow(call1("cos", u.clone()), num(2.))), du)
                }
                "cot" if args.len() == 1 => {
                    let du = derive_tree(u, deg, work)?;
                    mul(div(neg(k_trig()), pow(call1("sin", u.clone()), num(2.))), du)
                }
                "sec" if args.len() == 1 => {
                    let du = derive_tree(u, deg, work)?;
                    mul(
                        mul(k_trig(), mul(call1("sec", u.clone()), call1("tan", u.clone()))),
                        du,
                    )
                }
                "csc" if args.len() == 1 => {
                    let du = derive_tree(u, deg, work)?;
                    mul(
                        mul(
                            neg(k_trig()),
                            mul(call1("csc", u.clone()), call1("cot", u.clone())),
                        ),
                        du,
                    )
                }
                "asin" | "arcsin" if args.len() == 1 => {
                    let du = derive_tree(u, deg, work)?;
                    mul(
                        div(k_inv(), call1("sqrt", sub(num(1.), pow(u.clone(), num(2.))))),
                        du,
                    )
                }
                "acos" | "arccos" if args.len() == 1 => {
                    let du = derive_tree(u, deg, work)?;
                    mul(
                        div(
                            neg(k_inv()),
                            call1("sqrt", sub(num(1.), pow(u.clone(), num(2.)))),
                        ),
                        du,
                    )
                }
                "atan" | "arctan" if args.len() == 1 => {
                    let du = derive_tree(u, deg, work)?;
                    mul(div(k_inv(), add(num(1.), pow(u.clone(), num(2.)))), du)
                }
                "sinh" if args.len() == 1 => mul(call1("cosh", u.clone()), derive_tree(u, deg, work)?),
                "cosh" if args.len() == 1 => mul(call1("sinh", u.clone()), derive_tree(u, deg, work)?),
                "tanh" if args.len() == 1 => mul(
                    div(num(1.), pow(call1("cosh", u.clone()), num(2.))),
                    derive_tree(u, deg, work)?,
                ),
                "exp" if args.len() == 1 => mul(call1("exp", u.clone()), derive_tree(u, deg, work)?),
                "ln" if args.len() == 1 => div(derive_tree(u, deg, work)?, u.clone()),
                "lg" if args.len() == 1 => {
                    div(derive_tree(u, deg, work)?, mul(u.clone(), call1("ln", num(10.))))
                }
                "log" if args.len() == 1 => {
                    div(derive_tree(u, deg, work)?, mul(u.clone(), call1("ln", num(10.))))
                }
                "log" if args.len() == 2 && !contains_x(u) => {
                    let v = &args[1];
                    div(
                        derive_tree(v, deg, work)?,
                        mul(v.clone(), call1("ln", u.clone())),
                    )
                }
                "log" if args.len() == 2 => {
                    let ratio = div(call1("ln", args[1].clone()), call1("ln", u.clone()));
                    derive_tree(&ratio, deg, work)?
                }
                "sqrt" if args.len() == 1 => div(
                    derive_tree(u, deg, work)?,
                    mul(num(2.), call1("sqrt", u.clone())),
                ),
                "cbrt" if args.len() == 1 => div(
                    derive_tree(u, deg, work)?,
                    mul(num(3.), pow(call1("cbrt", u.clone()), num(2.))),
                ),
                "nroot" if args.len() == 2 && !contains_x(&args[1]) => {
                    let k = &args[1];
                    if is_exact_num(k, 0.) { return None; }
                    if is_exact_num(k, 1.) {
                        derive_tree(u, deg, work)?
                    } else {
                        div(derive_tree(u, deg, work)?, mul(k.clone(), pow(t.clone(), sub(k.clone(), num(1.)))))
                    }
                }
                "abs" if args.len() == 1 => {
                    // u / |u| * u' is undefined (NaN) at u = 0, matching mathematical nondifferentiability.
                    mul(div(u.clone(), call1("abs", u.clone())), derive_tree(u, deg, work)?)
                }
                "pow" if args.len() == 2 => {
                    derive_tree(&pow(u.clone(), args[1].clone()), deg, work)?
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    bounded(&res, None)?;
    Some(res)
}

fn is_exact_num(t: &Tree, target: f64) -> bool {
    matches!(t, Tree::Num(n) if *n == target)
}

fn structurally_equal(a: &Tree, b: &Tree) -> bool {
    match (a, b) {
        (Tree::Num(x), Tree::Num(y)) => x.to_bits() == y.to_bits() || (*x == 0.0 && *y == 0.0),
        (Tree::VarX, Tree::VarX) | (Tree::VarY, Tree::VarY) => true,
        (Tree::Param(i), Tree::Param(j)) => i == j,
        (Tree::Op(o1, a1, b1), Tree::Op(o2, a2, b2)) => {
            o1 == o2 && structurally_equal(a1, a2) && structurally_equal(b1, b2)
        }
        (Tree::Call(n1, a1), Tree::Call(n2, a2)) => {
            n1 == n2
                && a1.len() == a2.len()
                && a1.iter().zip(a2).all(|(x, y)| structurally_equal(x, y))
        }
        _ => false,
    }
}

fn split_coeff(t: Tree) -> (f64, Tree) {
    match t {
        Tree::Call(name, mut args) if name == "-" && args.len() == 1 => {
            let (c, inner) = split_coeff(args.remove(0));
            (-c, inner)
        }
        Tree::Op(b'*', a, b) => match (*a, *b) {
            (Tree::Num(k), rest) => (k, rest),
            (rest, Tree::Num(k)) => (k, rest),
            (la, lb) => (1., mul(la, lb)),
        },
        other => (1., other),
    }
}

fn make_term(coeff: f64, base: Tree) -> Tree {
    if coeff == 0.0 {
        num(0.)
    } else if coeff == 1.0 {
        base
    } else if coeff == -1.0 {
        neg(base)
    } else if coeff < 0. {
        neg(mul(num(-coeff), base))
    } else {
        mul(num(coeff), base)
    }
}

fn flatten_add(
    t: Tree,
    sign: f64,
    out: &mut Vec<(f64, f64, Tree)>,
    const_sum: &mut f64,
    const_max: &mut f64,
) {
    match t {
        Tree::Num(n) => {
            let v = sign * n;
            *const_sum += v;
            *const_max = const_max.max(v.abs());
        }
        Tree::Op(b'+', a, b) => {
            flatten_add(*a, sign, out, const_sum, const_max);
            flatten_add(*b, sign, out, const_sum, const_max);
        }
        Tree::Op(b'-', a, b) => {
            flatten_add(*a, sign, out, const_sum, const_max);
            flatten_add(*b, -sign, out, const_sum, const_max);
        }
        Tree::Call(name, mut args) if name == "-" && args.len() == 1 => {
            flatten_add(args.remove(0), -sign, out, const_sum, const_max);
        }
        other => {
            let (c, base) = split_coeff(other);
            let c = sign * c;
            if let Some(entry) = out.iter_mut().find(|(_, _, b)| structurally_equal(b, &base)) {
                entry.0 += c;
                entry.1 = entry.1.max(c.abs());
            } else {
                out.push((c, c.abs(), base));
            }
        }
    }
}

fn simplify_once(t: Tree) -> Tree {
    match t {
        Tree::Call(name, mut args) => {
            let args: Vec<Tree> = args.drain(..).map(simplify_once).collect();
            if name == "-" && args.len() == 1 {
                let x = args.into_iter().next().unwrap();
                return match x {
                    Tree::Num(n) => num(if n == 0. { 0. } else { -n }),
                    Tree::Call(ref cn, ref ca) if cn == "-" && ca.len() == 1 => ca[0].clone(),
                    other => neg(other),
                };
            }
            if args.len() == 1 {
                match (name.as_str(), &args[0]) {
                    ("sin" | "tan", x) if is_exact_num(x, 0.) => return num(0.),
                    ("cos" | "exp", x) if is_exact_num(x, 0.) => return num(1.),
                    ("ln", x) if is_exact_num(x, 1.) => return num(0.),
                    ("sqrt", x) if is_exact_num(x, 0.) => return num(0.),
                    ("sqrt", x) if is_exact_num(x, 1.) => return num(1.),
                    _ => {}
                }
            }
            Tree::Call(name, args)
        }
        Tree::Op(op, a, b) => {
            let l = simplify_once(*a);
            let r = simplify_once(*b);
            match op {
                b'+' => {
                    if let (Tree::Num(x), Tree::Num(y)) = (&l, &r) {
                        if (x + y).is_finite() {
                            return num(x + y);
                        }
                    }
                    if is_exact_num(&l, 0.) {
                        return r;
                    }
                    if is_exact_num(&r, 0.) {
                        return l;
                    }
                    if let Tree::Call(ref cn, ref ca) = r {
                        if cn == "-" && ca.len() == 1 {
                            return sub(l, ca[0].clone());
                        }
                    }
                    if let Tree::Num(y) = r {
                        if y < 0. {
                            return sub(l, num(-y));
                        }
                    }
                    // Combine additive terms with relative cancellation check (never drop small nonzero terms)
                    let mut terms = Vec::new();
                    let mut csum = 0.;
                    let mut cmax = 0.;
                    flatten_add(add(l, r), 1., &mut terms, &mut csum, &mut cmax);
                    terms.retain(|(c, _, _)| *c != 0.);
                    let mut acc: Option<Tree> = None;
                    for (c, _, base) in terms {
                        match acc {
                            None => acc = Some(make_term(c, base)),
                            Some(prev) => {
                                if c < 0. {
                                    acc = Some(sub(prev, make_term(-c, base)));
                                } else {
                                    acc = Some(add(prev, make_term(c, base)));
                                }
                            }
                        }
                    }
                    if csum != 0. {
                        acc = Some(match acc {
                            None => num(csum),
                            Some(prev) if csum < 0. => sub(prev, num(-csum)),
                            Some(prev) => add(prev, num(csum)),
                        });
                    }
                    acc.unwrap_or_else(|| num(0.))
                }
                b'-' => {
                    if let (Tree::Num(x), Tree::Num(y)) = (&l, &r) {
                        if (x - y).is_finite() {
                            return num(x - y);
                        }
                    }
                    if is_exact_num(&r, 0.) {
                        return l;
                    }
                    if is_exact_num(&l, 0.) {
                        return neg(r);
                    }
                    if structurally_equal(&l, &r) {
                        return num(0.);
                    }
                    if let Tree::Call(ref cn, ref ca) = r {
                        if cn == "-" && ca.len() == 1 {
                            return add(l, ca[0].clone());
                        }
                    }
                    if let Tree::Num(y) = r {
                        if y < 0. {
                            return add(l, num(-y));
                        }
                    }
                    sub(l, r)
                }
                b'*' => {
                    if let (Tree::Num(x), Tree::Num(y)) = (&l, &r) {
                        if (x * y).is_finite() {
                            return num(x * y);
                        }
                    }
                    if is_exact_num(&l, 0.) || is_exact_num(&r, 0.) {
                        return num(0.);
                    }
                    if is_exact_num(&l, 1.) {
                        return r;
                    }
                    if is_exact_num(&r, 1.) {
                        return l;
                    }
                    if is_exact_num(&l, -1.) {
                        return neg(r);
                    }
                    if is_exact_num(&r, -1.) {
                        return neg(l);
                    }
                    // Lift unary negation
                    if let Tree::Call(ref cn, ref ca) = l {
                        if cn == "-" && ca.len() == 1 {
                            return neg(mul(ca[0].clone(), r));
                        }
                    }
                    if let Tree::Call(ref cn, ref ca) = r {
                        if cn == "-" && ca.len() == 1 {
                            return neg(mul(l, ca[0].clone()));
                        }
                    }
                    // Canonical numeric factor ordering & folding
                    if let Tree::Num(k) = r {
                        if !matches!(l, Tree::Num(_)) {
                            return mul(num(k), l);
                        }
                    }
                    if let (Tree::Num(k1), Tree::Op(b'*', a2, b2)) = (&l, &r) {
                        if let Tree::Num(k2) = a2.as_ref() {
                            if (k1 * k2).is_finite() {
                                return mul(num(k1 * k2), (**b2).clone());
                            }
                        }
                    }
                    if let (Tree::Op(b'*', a1, b1), Tree::Num(k2)) = (&l, &r) {
                        if let Tree::Num(k1) = a1.as_ref() {
                            if (k1 * k2).is_finite() {
                                return mul(num(k1 * k2), (**b1).clone());
                            }
                        }
                    }
                    if let (Tree::Op(b'*', a1, b1), Tree::Op(b'*', a2, b2)) = (&l, &r) {
                        if let (Tree::Num(k1), Tree::Num(k2)) = (a1.as_ref(), a2.as_ref()) {
                            if (k1 * k2).is_finite() {
                                return mul(num(k1 * k2), mul((**b1).clone(), (**b2).clone()));
                            }
                        }
                    }
                    if let (Tree::Num(k), Tree::Op(b'/', num_t, den_t)) = (&l, &r) {
                        if is_exact_num(num_t, 1.) {
                            return div(num(*k), (**den_t).clone());
                        }
                    }
                    // sqrt(u) * sqrt(u) -> u only when u is constant (preserves domain u >= 0 for x)
                    if let (Tree::Call(n1, a1), Tree::Call(n2, a2)) = (&l, &r) {
                        if n1 == "sqrt"
                            && n2 == "sqrt"
                            && a1.len() == 1
                            && a2.len() == 1
                            && !contains_x(&a1[0])
                            && structurally_equal(&a1[0], &a2[0])
                        {
                            return a1[0].clone();
                        }
                    }
                    // x^n1 * x^n2 -> x^(n1+n2) only for same-sign integer exponents (preserves domain)
                    match (&l, &r) {
                        (Tree::Op(b'^', b1, e1), Tree::Op(b'^', b2, e2))
                            if structurally_equal(b1, b2) =>
                        {
                            if let (Tree::Num(n1), Tree::Num(n2)) = (e1.as_ref(), e2.as_ref()) {
                                if n1.fract() == 0. && n2.fract() == 0. && n1 * n2 > 0. {
                                    return pow((**b1).clone(), num(n1 + n2));
                                }
                            }
                        }
                        (Tree::Op(b'^', b1, e1), other) if structurally_equal(b1, other) => {
                            if let Tree::Num(n1) = e1.as_ref() {
                                if n1.fract() == 0. && *n1 > 0. {
                                    return pow((**b1).clone(), num(n1 + 1.));
                                }
                            }
                        }
                        (other, Tree::Op(b'^', b2, e2)) if structurally_equal(b2, other) => {
                            if let Tree::Num(n2) = e2.as_ref() {
                                if n2.fract() == 0. && *n2 > 0. {
                                    return pow((**b2).clone(), num(n2 + 1.));
                                }
                            }
                        }
                        _ => {}
                    }
                    mul(l, r)
                }
                b'/' => {
                    if let (Tree::Num(x), Tree::Num(y)) = (&l, &r) {
                        if *y != 0. {
                            let q = x / y;
                            if q.is_finite()
                                && (q == q.round()
                                    || (q.abs() >= 1. && (q - q.round()).abs() <= 1e-12 * q.abs()))
                            {
                                return num(q);
                            }
                        }
                    }
                    if is_exact_num(&l, 0.) && !is_exact_num(&r, 0.) {
                        return num(0.);
                    }
                    if is_exact_num(&r, 1.) {
                        return l;
                    }
                    if is_exact_num(&r, -1.) {
                        return neg(l);
                    }
                    // (k * a) / k -> a (exact equality only)
                    if let (Tree::Op(b'*', f1, f2), Tree::Num(d)) = (&l, &r) {
                        if *d != 0. {
                            if let Tree::Num(k) = f1.as_ref() {
                                if k == d {
                                    return (**f2).clone();
                                }
                            }
                            if let Tree::Num(k) = f2.as_ref() {
                                if k == d {
                                    return (**f1).clone();
                                }
                            }
                        }
                    }
                    // a / (b / c) -> (a * c) / b
                    if let Tree::Op(b'/', bn, bd) = r {
                        return div(mul(l, *bd), *bn);
                    }
                    // (a / b) / c -> a / (b * c)
                    if let Tree::Op(b'/', an, ad) = l {
                        return div(*an, mul(*ad, r));
                    }
                    div(l, r)
                }
                b'^' => {
                    if let (Tree::Num(x), Tree::Num(y)) = (&l, &r) {
                        let v = super::expr::real_pow(*x, *y);
                        if v.is_finite()
                            && (y.fract() == 0.
                                || (v.abs() >= 1. && (v - v.round()).abs() <= 1e-12 * v.abs()))
                        {
                            return num(v);
                        }
                    }
                    if is_exact_num(&r, 0.) {
                        return num(1.);
                    }
                    if is_exact_num(&r, 1.) {
                        return l;
                    }
                    if is_exact_num(&l, 1.) {
                        return num(1.);
                    }
                    // Only collapse (base^e1)^e2 when both exponents are nonzero integers and not both negative
                    if let Tree::Op(b'^', ref base, ref exp1) = l {
                        if let (Tree::Num(e1), Tree::Num(e2)) = (exp1.as_ref(), &r) {
                            let prod = e1 * e2;
                            if e1.fract() == 0.0
                                && e2.fract() == 0.0
                                && *e1 != 0.0
                                && *e2 != 0.0
                                && !(*e1 < 0.0 && *e2 < 0.0)
                                && prod.is_finite()
                            {
                                return pow((**base).clone(), num(prod));
                            }
                        }
                    }
                    pow(l, r)
                }
                _ => Tree::Op(op, Box::new(l), Box::new(r)),
            }
        }
        other => other,
    }
}

pub(super) fn simplify(mut t: Tree) -> Tree {
    for _ in 0..6 {
        if bounded(&t, None).is_none() { return t; }
        let next = simplify_once(t.clone());
        if bounded(&next, None).is_none() { return t; }
        if structurally_equal(&next, &t) {
            return next;
        }
        t = next;
    }
    t
}

pub(super) fn fmt_sym_num(v: f64) -> String {
    if !v.is_finite() {
        return "未定义".into();
    }
    if v == 0.0 {
        return "0".into();
    }
    if (1e-4..1e9).contains(&v.abs()) {
        v.to_string()
    } else {
        format!("{v:e}")
    }
}

pub(super) fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "未定义".into();
    }
    let x = if v.abs() < 1e-10 { 0. } else { v };
    if (x - x.round()).abs() < 1e-9 && x.abs() < 1e12 {
        return format!("{}", x.round() as i64);
    }
    let s = format!("{x:.5}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn prec_of(t: &Tree) -> u8 {
    match t {
        Tree::Op(b'+', ..) | Tree::Op(b'-', ..) => 1,
        Tree::Op(b'*', ..) | Tree::Op(b'/', ..) => 2,
        Tree::Call(n, a) if n == "-" && a.len() == 1 => 3,
        Tree::Op(b'^', ..) => 4,
        _ => 5,
    }
}

pub(super) fn format_tree(t: &Tree, params: &[String], nodes: &[String]) -> String {
    let f = |x: &Tree| format_tree(x, params, nodes);
    let wrap = |x: &Tree, min_p: u8| {
        let s = f(x);
        if prec_of(x) < min_p {
            format!("({s})")
        } else {
            s
        }
    };
    match t {
        Tree::Num(n) => fmt_sym_num(*n),
        Tree::VarX => "x".into(),
        Tree::VarY => "y".into(),
        Tree::Param(i) => params.get(*i).cloned().unwrap_or_else(|| format!("p{i}")),
        Tree::Geo(_) => "geo".into(),
        Tree::Call(n, args) if n == "-" && args.len() == 1 => {
            let inner = &args[0];
            if prec_of(inner) < 3 {
                format!("-({})", f(inner))
            } else {
                format!("-{}", f(inner))
            }
        }
        Tree::Call(n, args) => {
            let inner: Vec<String> = args.iter().map(f).collect();
            format!("{n}({})", inner.join(", "))
        }
        Tree::Op(b'+', a, b) => format!("{} + {}", f(a), f(b)),
        Tree::Op(b'-', a, b) => {
            let rhs = if prec_of(b) <= 1 {
                format!("({})", f(b))
            } else {
                f(b)
            };
            format!("{} - {}", f(a), rhs)
        }
        Tree::Op(b'*', a, b) => {
            let left_str = f(a);
            let implicit = matches!(a.as_ref(), Tree::Num(_))
                && !left_str.contains('e')
                && matches!(
                    b.as_ref(),
                    Tree::VarX
                        | Tree::VarY
                        | Tree::Param(_)
                        | Tree::Call(..)
                        | Tree::Op(b'^', ..)
                )
                && !matches!(b.as_ref(), Tree::Call(n, _) if n == "-");
            if implicit {
                format!("{left_str}{}", f(b))
            } else {
                format!("{} * {}", wrap(a, 2), wrap(b, 2))
            }
        }
        Tree::Op(b'/', a, b) => format!("{} / {}", wrap(a, 2), wrap(b, 3)),
        Tree::Op(b'^', a, b) => {
            let base = if prec_of(a) < 4 || matches!(a.as_ref(), Tree::Op(b'^', ..)) {
                format!("({})", f(a))
            } else {
                f(a)
            };
            if is_exact_num(b, 2.) {
                format!("{base}²")
            } else if is_exact_num(b, 3.) {
                format!("{base}³")
            } else {
                format!("{base}^{}", wrap(b, 4))
            }
        }
        _ => String::new(),
    }
}

fn push_term(out: &mut String, coeff: f64, sym: &str) {
    if !coeff.is_finite() || coeff.abs() < 1e-9 {
        return;
    }
    let neg_c = coeff < 0.;
    let mag = coeff.abs();
    if out.is_empty() {
        if neg_c {
            out.push('-');
        }
    } else if neg_c {
        out.push_str(" - ");
    } else {
        out.push_str(" + ");
    }
    if sym.is_empty() {
        out.push_str(&fmt_num(mag));
    } else if (mag - 1.).abs() < 1e-9 {
        out.push_str(sym);
    } else {
        out.push_str(&fmt_num(mag));
        out.push_str(sym);
    }
}

pub(super) fn format_circle_eq(cx: f64, cy: f64, r: f64, general: bool) -> String {
    if !(cx + cy + r).is_finite() || r <= 1e-12 {
        return String::new();
    }
    if general {
        let mut lhs = String::new();
        push_term(&mut lhs, 1., "x²");
        push_term(&mut lhs, 1., "y²");
        push_term(&mut lhs, -2. * cx, "x");
        push_term(&mut lhs, -2. * cy, "y");
        push_term(&mut lhs, cx * cx + cy * cy - r * r, "");
        format!("{lhs} = 0")
    } else {
        let part = |var: &str, c: f64| {
            if c.abs() < 1e-9 {
                format!("{var}²")
            } else if c > 0. {
                format!("({var} - {})²", fmt_num(c))
            } else {
                format!("({var} + {})²", fmt_num(-c))
            }
        };
        format!("{} + {} = {}", part("x", cx), part("y", cy), fmt_num(r * r))
    }
}

pub(super) fn format_line_eq(p: P, d: P, slope_intercept: bool) -> String {
    if !p.valid() || !d.valid() || d.len() < 1e-12 {
        return String::new();
    }
    if d.0.abs() < 1e-12 {
        return format!("x = {}", fmt_num(p.0));
    }
    if d.1.abs() < 1e-12 {
        return format!("y = {}", fmt_num(p.1));
    }
    if slope_intercept {
        let m = d.1 / d.0;
        let b = p.1 - m * p.0;
        let mut rhs = String::new();
        push_term(&mut rhs, m, "x");
        push_term(&mut rhs, b, "");
        if rhs.is_empty() {
            rhs.push('0');
        }
        format!("y = {rhs}")
    } else {
        // Normal form a*x + b*y = c where (a, b) = (-d.1, d.0)
        let mut a = -d.1;
        let mut b = d.0;
        let mut c = a * p.0 + b * p.1;
        // Scale by 1/|b| or 1/|a| so coefficients stay clean (e.g. 2x - y = 3)
        let scale = if a.abs() >= b.abs() { b.abs() } else { a.abs() };
        let scale = if scale > 1e-6 { scale } else { a.hypot(b) };
        a /= scale;
        b /= scale;
        c /= scale;
        if a < -1e-9 || (a.abs() <= 1e-9 && b < 0.) {
            a = -a;
            b = -b;
            c = -c;
        }
        let mut lhs = String::new();
        push_term(&mut lhs, a, "x");
        push_term(&mut lhs, b, "y");
        format!("{lhs} = {}", fmt_num(c))
    }
}

fn format_quadratic(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> String {
    let lead = [a.abs(), b.abs(), c.abs(), d.abs(), e.abs()]
        .into_iter()
        .fold(0., f64::max);
    if lead < 1e-12 {
        return String::new();
    }
    let sign = if a.abs() >= 1e-9 {
        if a < 0. { -1. } else { 1. }
    } else if c.abs() >= 1e-9 {
        if c < 0. { -1. } else { 1. }
    } else {
        1.
    };
    let s = sign / lead;
    let mut lhs = String::new();
    push_term(&mut lhs, a * s, "x²");
    push_term(&mut lhs, b * s, "xy");
    push_term(&mut lhs, c * s, "y²");
    push_term(&mut lhs, d * s, "x");
    push_term(&mut lhs, e * s, "y");
    push_term(&mut lhs, f * s, "");
    format!("{lhs} = 0")
}

pub(super) fn format_conic_eq(path: &Path) -> String {
    match *path {
        Path::Focus(f, u, d_val, k, h) => {
            // (x-fx)^2 + (y-fy)^2 = (d_val - L)^2 where L = px*(x-fx) + py*(y-fy)
            let px = k * u.0 - h * u.1;
            let py = k * u.1 + h * u.0;
            let a = 1. - px * px;
            let b = -2. * px * py;
            let c = 1. - py * py;
            let s0 = d_val + px * f.0 + py * f.1;
            // Expand (x-fx)^2 + (y-fy)^2 - (s0 - px*x - py*y)^2
            let d = -2. * f.0 + 2. * s0 * px;
            let e = -2. * f.1 + 2. * s0 * py;
            let ff = f.0 * f.0 + f.1 * f.1 - s0 * s0;
            format_quadratic(a, b, c, d, e, ff)
        }
        Path::Five(_, q) => {
            // q is homogeneous 3x3 symmetric matrix for [1, x, y]
            format_quadratic(q[1][1], 2. * q[1][2], q[2][2], 2. * q[0][1], 2. * q[0][2], q[0][0])
        }
        _ => String::new(),
    }
}

fn gcd_i64(mut a: i64, mut b: i64) -> i64 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

fn fmt_coeff_sym(p: i64, q: i64, sym: &str) -> String {
    let g = gcd_i64(p, q);
    let (pn, qn) = (p / g, q / g);
    let neg = pn < 0;
    let mag = pn.abs();
    let head = if sym.is_empty() {
        format!("{mag}")
    } else if mag == 1 {
        sym.to_owned()
    } else {
        format!("{mag}{sym}")
    };
    let sign = if neg { "-" } else { "" };
    if qn == 1 {
        format!("{sign}{head}")
    } else {
        format!("{sign}{head}/{qn}")
    }
}

fn match_rational(v: f64, max_q: i64, max_p: i64, tol: f64) -> Option<(i64, i64)> {
    for q in 1..=max_q {
        let p = (v * q as f64).round() as i64;
        if p.abs() > max_p {
            continue;
        }
        if (v - p as f64 / q as f64).abs() <= tol && gcd_i64(p, q) == 1 {
            return Some((p, q));
        }
    }
    None
}

pub(super) fn format_exact(v: f64) -> String {
    if !v.is_finite() {
        return String::new();
    }
    if v.abs() < 1e-10 {
        return "0".into();
    }
    let tol = 1e-8 * (1. + v.abs());

    // 1. Integer
    if v.abs() <= 1e9 && (v - v.round()).abs() < 1e-9 {
        return format!("{}", v.round() as i64);
    }
    // 2. Simple rational p/q
    if let Some((p, q)) = match_rational(v, 60, 600, tol) {
        if q >= 2 {
            return fmt_coeff_sym(p, q, "");
        }
    }
    // 3. Rational multiple of π
    if let Some((p, q)) = match_rational(v / PI, 24, 120, tol / PI) {
        if p != 0 {
            return fmt_coeff_sym(p, q, "π");
        }
    }
    // 4. Single quadratic radical (p√d)/q
    for &d in &[2i64, 3, 5, 6, 7, 10, 11, 13, 14, 15] {
        let sd = (d as f64).sqrt();
        if let Some((p, q)) = match_rational(v / sd, 24, 60, tol / sd) {
            if p != 0 {
                return fmt_coeff_sym(p, q, &format!("√{d}"));
            }
        }
    }
    // 5. Rational linear combination with π: (p/q)π + (r/s)
    for q in 1..=12i64 {
        for p_abs in 1..=36i64 {
            for sign in [1i64, -1] {
                let p = sign * p_abs;
                if gcd_i64(p, q) != 1 {
                    continue;
                }
                let rem = v - (p as f64 / q as f64) * PI;
                if let Some((r, s)) = match_rational(rem, 12, 60, tol) {
                    if r != 0 {
                        let pi_part = fmt_coeff_sym(p, q, "π");
                        let c_part = fmt_coeff_sym(r.abs(), s, "");
                        return if r > 0 {
                            format!("{pi_part} + {c_part}")
                        } else {
                            format!("{pi_part} - {c_part}")
                        };
                    }
                }
            }
        }
    }
    // 6. Rational linear combination with quadratic radical: (a + b√d)/q
    for &d in &[2i64, 3, 5, 6, 7] {
        let sd = (d as f64).sqrt();
        for q in 1..=12i64 {
            for b_abs in 1..=12i64 {
                for sign in [1i64, -1] {
                    let b = sign * b_abs;
                    let a_f = v * q as f64 - b as f64 * sd;
                    let a = a_f.round() as i64;
                    if a == 0 || a.abs() > 24 {
                        continue;
                    }
                    if (v - (a as f64 + b as f64 * sd) / q as f64).abs() <= tol {
                        let g = gcd_i64(gcd_i64(a, b), q);
                        let (an, bn, qn) = (a / g, b / g, q / g);
                        let b_mag = if bn.abs() == 1 {
                            format!("√{d}")
                        } else {
                            format!("{}√{d}", bn.abs())
                        };
                        let num_s = if bn > 0 {
                            format!("{an} + {b_mag}")
                        } else {
                            format!("{an} - {b_mag}")
                        };
                        return if qn == 1 {
                            num_s
                        } else {
                            format!("({num_s})/{qn}")
                        };
                    }
                }
            }
        }
    }
    // 7. Rational multiple of e or ln(k)
    let e_val = std::f64::consts::E;
    if let Some((p, q)) = match_rational(v / e_val, 12, 24, tol / e_val) {
        if p != 0 {
            return fmt_coeff_sym(p, q, "e");
        }
    }
    for &k in &[2i64, 3, 5, 10] {
        let lk = (k as f64).ln();
        if let Some((p, q)) = match_rational(v / lk, 12, 24, tol / lk) {
            if p != 0 {
                return fmt_coeff_sym(p, q, &format!("ln({k})"));
            }
        }
    }
    String::new()
}

pub(super) fn format_exact_point(x: f64, y: f64) -> String {
    let ex = format_exact(x);
    let ey = format_exact(y);
    if ex.is_empty() && ey.is_empty() {
        return String::new();
    }
    let sx = if ex.is_empty() { fmt_num(x) } else { ex };
    let sy = if ey.is_empty() { fmt_num(y) } else { ey };
    format!("({sx}, {sy})")
}
