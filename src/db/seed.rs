//! Predefined data, upserted on every startup.
//!
//! - To add an entry, append a line to the matching array.
//! - Changing a non-key field (e.g. a colour) updates the existing row.
//! - Renaming an entry creates a NEW row; the old one stays in the database.
//! - Removing a line does NOT delete anything from the database.
//!
//! Upserts only write when a value changed, so a normal startup performs no
//! writes. The caller runs everything in one transaction.

use rusqlite::{Connection, params};

use crate::error::Result;
use crate::model::{Category, Id};

/// (name, colour as 0xRRGGBB tuned for dark terminal backgrounds)
const PLATFORMS: &[(&str, u32)] = &[
    ("Codeforces", 0x1F8ACB),
    ("AtCoder", 0xA0A0A0),
    ("CSES", 0xFF8700),
    ("LeetCode", 0xFFA116),
    ("CodeChef", 0xA67C52),
    ("SPOJ", 0x3C8DBC),
    ("Kattis", 0xF3C300),
    ("UVa Online Judge", 0xC0392B),
    ("HackerRank", 0x2EC866),
    ("USACO", 0x6C5CE7),
    ("Vjudge", 0x16A085),
    ("POJ", 0xE84393),
    ("LightOJ", 0x00B8D4),
    ("Project Euler", 0x8BC34A),
    ("HDU", 0xCB89D9),
    ("QOJ", 0xFF6B6B),
    ("beecrowd", 0xD4AC0D),
    ("Library Checker", 0xE0E0E0),
    ("oj.uz", 0xFF4FD8),
    ("Timus", 0x81D4FA),
    ("AOJ", 0x7986CB),
    ("DMOJ", 0xFFF176),
    ("Meta Hacker Cup", 0x90A4AE),
    ("LibreOJ", 0xA5D6A7),
    ("Luogu", 0xFFAB91),
    ("Toph", 0x4FC3F7),
];

/// (name, icon shown next to its topics, e.g. a Nerd Font glyph)
const CATEGORIES: &[(&str, &str)] = &[
    ("Combinatorics", "  "),
    ("Basics", " * "),
    ("Data Structures", "  "),
    ("Graph Theory", " 󱁊 "),
    ("Number Theory", "  "),
    ("Dynamic Programming", "  "),
    ("Math", "  "),
    ("Strings", "  "),
    ("Game Theory", "  "),
    ("Geometry", " 󰔷 "),
    ("Miscellaneous", " 󰎟 "),
];

/// (name, category name: must match a name in CATEGORIES)
const TOPICS: &[(&str, &str)] = &[
    ("Stars and bars", "Combinatorics"),
    ("Pigeonhole principle", "Combinatorics"),
    ("Basic counting", "Combinatorics"),
    ("Inclusion and exclusion", "Combinatorics"),
    ("Contribution technique", "Combinatorics"),
    ("Product trick", "Combinatorics"),
    ("Catalan numbers", "Combinatorics"),
    ("Catalan convolution", "Combinatorics"),
    ("Derangements", "Combinatorics"),
    ("Inclusion exclusion on multiples", "Combinatorics"),
    ("Lucas theorem", "Combinatorics"),
    ("nCr modulo any mod", "Combinatorics"),
    ("Legendre's formula", "Combinatorics"),
    ("Large factorials", "Combinatorics"),
    ("Binomial prefix sums", "Combinatorics"),
    ("Binomial prefix sums for fixed N", "Combinatorics"),
    ("Binomial sums by congruence", "Combinatorics"),
    ("Stirling numbers", "Combinatorics"),
    ("Integer partitions", "Combinatorics"),
    ("Bell numbers", "Combinatorics"),
    ("Bertrand's Ballot theorem", "Combinatorics"),
    ("Burnside's lemma", "Combinatorics"),
    ("Hook length formula", "Combinatorics"),
    ("LGV lemma", "Combinatorics"),
    ("Greedy", "Basics"),
    ("Constructive", "Basics"),
    ("Binary search", "Basics"),
    ("Recursion", "Basics"),
    ("Prefix sum", "Basics"),
    ("Prefix XOR", "Basics"),
    ("Pairs and tuples", "Basics"),
    ("Vector", "Basics"),
    ("Stack", "Basics"),
    ("Queue", "Basics"),
    ("Priority queue", "Basics"),
    ("Deque", "Basics"),
    ("Set", "Basics"),
    ("Multiset", "Basics"),
    ("Map", "Basics"),
    ("Bitset", "Basics"),
    ("Linked list", "Basics"),
    ("Two pointers", "Basics"),
    ("Sort", "Basics"),
    ("Divide and conquer", "Basics"),
    ("Difference array", "Basics"),
    ("Sliding window", "Basics"),
    ("Bit manipulation", "Basics"),
    ("XOR trick", "Basics"),
    ("Modular inverse", "Basics"),
    ("Binary exponentiation", "Basics"),
    ("Modular arithmetic", "Basics"),
    ("Segment tree", "Data Structures"),
    ("Segment tree with lazy propagation", "Data Structures"),
    ("Persistent segment tree", "Data Structures"),
    (
        "Persistent segment tree with lazy propagation",
        "Data Structures",
    ),
    ("2D segment tree", "Data Structures"),
    ("Dynamic segment tree", "Data Structures"),
    ("2D dynamic segment tree", "Data Structures"),
    ("Merge sort tree", "Data Structures"),
    ("Segment tree merging", "Data Structures"),
    ("Segment tree beats", "Data Structures"),
    ("XOR segment tree", "Data Structures"),
    ("Fenwick tree", "Data Structures"),
    ("Fenwick tree lower bound", "Data Structures"),
    ("Fenwick tree with range updates", "Data Structures"),
    ("2D Fenwick tree", "Data Structures"),
    ("2D Fenwick tree with range updates", "Data Structures"),
    ("Sparse table", "Data Structures"),
    ("DSU", "Data Structures"),
    ("Sparse table 2D", "Data Structures"),
    ("Trie", "Data Structures"),
    ("Persistent trie", "Data Structures"),
    ("Disjoint sparse table", "Data Structures"),
    ("DSU with rollback", "Data Structures"),
    ("Weighted DSU", "Data Structures"),
    ("Kruskal reconstruction tree", "Data Structures"),
    ("Persistent DSU", "Data Structures"),
    ("Partially persistent DSU", "Data Structures"),
    ("Small to large merging", "Data Structures"),
    ("SQRT decomposition", "Data Structures"),
    ("Light and heavy split", "Data Structures"),
    ("SQRT fragmented tree", "Data Structures"),
    ("Batch processing", "Data Structures"),
    ("SQRT split and rebuild", "Data Structures"),
    ("Mo's algorithm", "Data Structures"),
    ("Mo's with rollback", "Data Structures"),
    ("Mo's on tree", "Data Structures"),
    ("Mo's with updates", "Data Structures"),
    ("Centroid decomposition", "Data Structures"),
    ("HLD", "Data Structures"),
    ("Persistent centroid decomposition", "Data Structures"),
    ("Long path decomposition", "Data Structures"),
    ("Binary search tree", "Data Structures"),
    ("Treap", "Data Structures"),
    ("Implicit treap", "Data Structures"),
    ("Persistent treap", "Data Structures"),
    ("Rope", "Data Structures"),
    ("Splay tree", "Data Structures"),
    ("Link cut tree", "Data Structures"),
    ("Euler tour tree", "Data Structures"),
    ("Top tree", "Data Structures"),
    ("Link cut cactus", "Data Structures"),
    ("Ordered set", "Data Structures"),
    ("GP hash table", "Data Structures"),
    ("Wavelet tree", "Data Structures"),
    ("Cartesian tree", "Data Structures"),
    ("KD tree", "Data Structures"),
    ("SQRT tree", "Data Structures"),
    ("Permutation tree", "Data Structures"),
    ("PQ tree", "Data Structures"),
    ("Dynamic connectivity", "Data Structures"),
    ("Monotonic stack", "Data Structures"),
    ("Monotonic queue", "Data Structures"),
    ("Interval set", "Data Structures"),
    ("Persistent array", "Data Structures"),
    ("Persistent queue", "Data Structures"),
    ("Leftist heap", "Data Structures"),
    ("Venice technique", "Data Structures"),
    ("Offline queries", "Data Structures"),
    ("Static to dynamic trick", "Data Structures"),
    ("Divide and conquer on queries", "Data Structures"),
    ("CDQ divide and conquer", "Data Structures"),
    ("Queue undo trick", "Data Structures"),
    ("Priority queue undo trick", "Data Structures"),
    ("DFS", "Graph Theory"),
    ("BFS", "Graph Theory"),
    ("DFS tree", "Graph Theory"),
    ("MST", "Graph Theory"),
    ("Dijkstra", "Graph Theory"),
    ("Topological sorting", "Graph Theory"),
    ("Tree diameter", "Graph Theory"),
    ("Euler tour technique", "Graph Theory"),
    ("Inverse graph", "Graph Theory"),
    ("Binary lifting and LCA", "Graph Theory"),
    ("LCA in O(1)", "Graph Theory"),
    ("Strong orientation", "Graph Theory"),
    ("Maximum flow / Min cut", "Graph Theory"),
    ("Min cost max flow", "Graph Theory"),
    ("2 SAT", "Graph Theory"),
    ("Cycle detection", "Graph Theory"),
    ("Floyd Warshall", "Graph Theory"),
    ("Bellman Ford", "Graph Theory"),
    ("0/1 BFS", "Graph Theory"),
    ("Strongly connected components", "Graph Theory"),
    ("Incremental SCC", "Graph Theory"),
    ("Bridges and bridge tree", "Graph Theory"),
    ("Online bridges", "Graph Theory"),
    ("Articulation points and block-cut tree", "Graph Theory"),
    ("3-edge connectivity", "Graph Theory"),
    ("4-edge connectivity", "Graph Theory"),
    ("Dynamic k-connectivity", "Graph Theory"),
    ("Ear decomposition", "Graph Theory"),
    ("Bipolar orientation", "Graph Theory"),
    ("Steiner tree", "Graph Theory"),
    ("Boruvka's algorithm", "Graph Theory"),
    ("Minimum diameter spanning tree", "Graph Theory"),
    ("Manhattan MST", "Graph Theory"),
    ("Euclidean MST", "Graph Theory"),
    ("Directed MST", "Graph Theory"),
    ("Dynamic MST", "Graph Theory"),
    ("Kirchhoff's theorem", "Graph Theory"),
    ("Segment tree graph", "Graph Theory"),
    ("Johnson's algorithm", "Graph Theory"),
    ("Eppstein's algorithm", "Graph Theory"),
    ("Suurballe's algorithm", "Graph Theory"),
    ("A* search", "Graph Theory"),
    ("Minimum mean cycle", "Graph Theory"),
    ("Counting triangles and 4-cycles", "Graph Theory"),
    ("Virtual tree", "Graph Theory"),
    ("Rerooting", "Graph Theory"),
    ("Union of two tree paths", "Graph Theory"),
    ("Intersection of two tree paths", "Graph Theory"),
    ("Dynamic tree diameter", "Graph Theory"),
    ("3-SAT", "Graph Theory"),
    ("Difference constraints", "Graph Theory"),
    ("Eulerian path", "Graph Theory"),
    ("Hamiltonian path", "Graph Theory"),
    ("Hamiltonian path heuristics", "Graph Theory"),
    ("Maximum clique", "Graph Theory"),
    ("Maximum independent set", "Graph Theory"),
    ("Chromatic number", "Graph Theory"),
    ("Greedy coloring (Welsh-Powell)", "Graph Theory"),
    ("Chromatic polynomial", "Graph Theory"),
    ("Edge coloring", "Graph Theory"),
    ("Bipartite edge coloring", "Graph Theory"),
    ("Counting labeled graphs", "Graph Theory"),
    ("Prufer code", "Graph Theory"),
    ("Tutte's matrix tree theorem", "Graph Theory"),
    ("BEST theorem", "Graph Theory"),
    ("DAG reachability", "Graph Theory"),
    ("Incremental DAG reachability", "Graph Theory"),
    ("Dominator tree", "Graph Theory"),
    ("Cactus graphs", "Graph Theory"),
    ("Tournament graphs", "Graph Theory"),
    ("Chordal graphs", "Graph Theory"),
    ("Min cost flow with negative cycles", "Graph Theory"),
    ("Maximum closure", "Graph Theory"),
    ("Flow with lower bounds", "Graph Theory"),
    ("Gomory-Hu tree", "Graph Theory"),
    ("Stoer-Wagner algorithm", "Graph Theory"),
    ("Chinese postman problem", "Graph Theory"),
    ("Maximum density subgraph", "Graph Theory"),
    ("Planar min cut", "Graph Theory"),
    ("Max cut in planar graphs", "Graph Theory"),
    ("Bipartite matching", "Graph Theory"),
    ("Hungarian algorithm", "Graph Theory"),
    ("General matching", "Graph Theory"),
    ("General weighted matching", "Graph Theory"),
    ("Stable marriage", "Graph Theory"),
    ("Konig's theorem", "Graph Theory"),
    ("Hall's theorem", "Graph Theory"),
    ("Matching with determinants", "Graph Theory"),
    ("Dilworth's theorem", "Graph Theory"),
    ("Functional graphs", "Graph Theory"),
    ("Degree sequences", "Graph Theory"),
    ("Tree isomorphism", "Graph Theory"),
    ("Binarizing a tree", "Graph Theory"),
    ("Planarity check", "Graph Theory"),
    ("Prime factorization", "Number Theory"),
    ("Pollard Rho", "Number Theory"),
    ("Linear sieve", "Number Theory"),
    ("Segmented sieve", "Number Theory"),
    ("Miller-Rabin primality test", "Number Theory"),
    ("Prime gap", "Number Theory"),
    ("Prime counting function", "Number Theory"),
    ("Sigma function", "Number Theory"),
    ("Divisors", "Number Theory"),
    ("GCD and LCM", "Number Theory"),
    ("Harmonic numbers", "Number Theory"),
    ("Sieve of Eratosthenes", "Number Theory"),
    ("Wilson's theorem", "Number Theory"),
    ("Euler's totient function", "Number Theory"),
    ("Power towers", "Number Theory"),
    ("Mobius inversion", "Number Theory"),
    ("Dirichlet convolution", "Number Theory"),
    ("Min_25 sieve", "Number Theory"),
    ("Powerful number sieve", "Number Theory"),
    ("Euclidean algorithm", "Number Theory"),
    ("Extended Euclid", "Number Theory"),
    ("Linear congruences", "Number Theory"),
    ("Chicken McNugget theorem", "Number Theory"),
    ("Chinese remainder theorem", "Number Theory"),
    ("Primitive root", "Number Theory"),
    ("Multiplicative order", "Number Theory"),
    ("Discrete logarithm", "Number Theory"),
    ("Discrete root", "Number Theory"),
    ("Modular square root", "Number Theory"),
    ("Linear Diophantine equations", "Number Theory"),
    (
        "Linear Diophantine system with two equations",
        "Number Theory",
    ),
    ("Nonnegative linear combinations", "Number Theory"),
    (
        "Trivariable nonnegative Diophantine equation",
        "Number Theory",
    ),
    ("Sums of squares", "Number Theory"),
    ("Pell's equation", "Number Theory"),
    ("Sum of floors", "Number Theory"),
    ("Floor sum", "Number Theory"),
    ("Generalized floor sum", "Number Theory"),
    ("Fibonacci numbers", "Number Theory"),
    ("Phi field", "Number Theory"),
    ("Pisano period", "Number Theory"),
    ("Pythagorean triples", "Number Theory"),
    ("Mod of arithmetic progressions", "Number Theory"),
    ("Factorial number system", "Number Theory"),
    ("Stern-Brocot tree", "Number Theory"),
    ("Lifting the exponent lemma", "Number Theory"),
    ("Grundy numbers", "Game Theory"),
    ("Nimbers", "Game Theory"),
    ("Green Hackenbush", "Game Theory"),
    ("Blue-red Hackenbush", "Game Theory"),
    ("Games on graphs", "Game Theory"),
    ("Alpha-beta pruning", "Game Theory"),
    ("KMP", "Strings"),
    ("Z function", "Strings"),
    ("Bitset string matching", "Strings"),
    ("FFT string matching", "Strings"),
    ("String hashing", "Strings"),
    ("2D string hashing", "Strings"),
    ("XOR hashing", "Strings"),
    ("Multiset hashing", "Strings"),
    ("Aho-Corasick", "Strings"),
    ("Suffix array", "Strings"),
    ("Isomorphic suffix array", "Strings"),
    ("Dynamic suffix array", "Strings"),
    ("Suffix automaton", "Strings"),
    ("Suffix tree", "Strings"),
    ("Manacher's algorithm", "Strings"),
    ("Palindromic tree", "Strings"),
    ("Persistent palindromic tree", "Strings"),
    ("Longest common subsequence (LCS)", "Strings"),
    ("All substring LCS", "Strings"),
    ("Lyndon factorization (Duval)", "Strings"),
    ("Finding repetitions (Main-Lorentz)", "Strings"),
    ("Bracket sequences", "Strings"),
    ("Expression parsing", "Strings"),
    ("De Bruijn sequence", "Strings"),
    ("Knapsack", "Dynamic Programming"),
    ("Basic DP", "Dynamic Programming"),
    ("Digit DP", "Dynamic Programming"),
    ("Bitmask DP", "Dynamic Programming"),
    ("Divide and conquer optimization", "Dynamic Programming"),
    ("Knuth optimization", "Dynamic Programming"),
    ("Aliens trick", "Dynamic Programming"),
    ("1D1D DP optimization", "Dynamic Programming"),
    ("DP with data structures", "Dynamic Programming"),
    ("Convex hull trick", "Dynamic Programming"),
    ("Persistent convex hull trick", "Dynamic Programming"),
    ("Li Chao tree", "Dynamic Programming"),
    ("Persistent Li Chao tree", "Dynamic Programming"),
    ("Extended Li Chao tree", "Dynamic Programming"),
    ("SOS DP", "Dynamic Programming"),
    ("Dynamic submask count", "Dynamic Programming"),
    ("Subset convolution", "Dynamic Programming"),
    ("Open and close intervals", "Dynamic Programming"),
    ("Slope trick", "Dynamic Programming"),
    ("DP by doubling", "Dynamic Programming"),
    ("Tree knapsack", "Dynamic Programming"),
    (
        "Longest increasing subsequence (LIS)",
        "Dynamic Programming",
    ),
    ("Interval DP", "Dynamic Programming"),
    ("Edit distance", "Dynamic Programming"),
    ("DP on trees", "Dynamic Programming"),
    ("DP on DAGs", "Dynamic Programming"),
    ("DP on divisors", "Dynamic Programming"),
    ("DP on automata", "Dynamic Programming"),
    ("DP on convex polygons", "Dynamic Programming"),
    ("Connected component DP", "Dynamic Programming"),
    ("Broken profile DP", "Dynamic Programming"),
    ("Hirschberg's algorithm", "Dynamic Programming"),
    ("SMAWK algorithm", "Dynamic Programming"),
    ("Interval scheduling", "Miscellaneous"),
    ("Fractional knapsack", "Miscellaneous"),
    ("Huffman coding", "Miscellaneous"),
    ("Exchange arguments", "Miscellaneous"),
    ("Ternary search", "Miscellaneous"),
    ("Parallel binary search", "Miscellaneous"),
    ("Fraction binary search", "Miscellaneous"),
    ("Fracturing search", "Miscellaneous"),
    ("Interactive problems", "Miscellaneous"),
    ("Communication problems", "Miscellaneous"),
    ("Permutation cycles", "Miscellaneous"),
    ("Schreier-Sims algorithm", "Miscellaneous"),
    ("Matroid intersection", "Miscellaneous"),
    ("Big integers", "Miscellaneous"),
    ("Trygub numbers", "Miscellaneous"),
    ("Randomized algorithms", "Miscellaneous"),
    ("Birthday paradox", "Miscellaneous"),
    ("Coordinate compression", "Miscellaneous"),
    ("Meet in the middle", "Miscellaneous"),
    ("Invariants and monovariants", "Miscellaneous"),
    ("Manhattan and Chebyshev distance", "Miscellaneous"),
    ("Subarray GCD and OR trick", "Miscellaneous"),
    ("Bitwise partitioning", "Miscellaneous"),
    ("Inversions", "Miscellaneous"),
    ("Josephus problem", "Miscellaneous"),
    ("Gray code", "Miscellaneous"),
    ("Backtracking", "Miscellaneous"),
    ("Dynamic bitset", "Miscellaneous"),
    ("Pragmas", "Miscellaneous"),
    ("Majority vote (Boyer-Moore)", "Miscellaneous"),
    ("Implementation", "Miscellaneous"),
    ("Direction array", "Miscellaneous"),
    ("Euclidean geometry", "Geometry"),
    ("Points and vectors", "Geometry"),
    ("Polar sort", "Geometry"),
    ("Floating point precision", "Geometry"),
    ("Lines and segments", "Geometry"),
    ("Segment intersection", "Geometry"),
    ("Circles", "Geometry"),
    ("Circle tangents", "Geometry"),
    ("Circles of Apollonius", "Geometry"),
    ("Circle and polygon intersection", "Geometry"),
    ("Circle union", "Geometry"),
    ("Polygon union", "Geometry"),
    ("Polygons", "Geometry"),
    ("Polygon centroid", "Geometry"),
    ("Geometric median", "Geometry"),
    ("Convex hull", "Geometry"),
    ("Point in polygon", "Geometry"),
    ("Winding number", "Geometry"),
    ("Convex polygon queries", "Geometry"),
    ("Polygon cutting", "Geometry"),
    ("Tangents to a convex polygon", "Geometry"),
    ("Distance to a convex polygon", "Geometry"),
    ("Rotating calipers", "Geometry"),
    ("Maximum distance between convex polygons", "Geometry"),
    ("Minimum enclosing circle", "Geometry"),
    ("Polygon triangulation", "Geometry"),
    ("Maximum circle cover", "Geometry"),
    ("Maximum inscribed circle", "Geometry"),
    ("3D vectors", "Geometry"),
    ("Lines and planes (3D)", "Geometry"),
    ("Plane coordinate system (3D)", "Geometry"),
    ("Triangle distance (3D)", "Geometry"),
    ("Spherical geometry", "Geometry"),
    ("Minimum enclosing sphere", "Geometry"),
    ("Polyhedra and solids", "Geometry"),
    ("3D convex hull", "Geometry"),
    ("Delaunay and Voronoi", "Geometry"),
    ("Half-plane intersection", "Geometry"),
    ("Dynamic half-plane intersection", "Geometry"),
    ("Minkowski sum", "Geometry"),
    ("Dynamic convex hull", "Geometry"),
    ("Convex layers", "Geometry"),
    ("Pick's theorem", "Geometry"),
    ("Lattice points in polygons", "Geometry"),
    ("Sweep line", "Geometry"),
    ("Closest pair of points", "Geometry"),
    ("Rectangle union", "Geometry"),
    ("Segment intersection sweep", "Geometry"),
    ("Vertical decomposition", "Geometry"),
    ("Planar graph faces", "Geometry"),
    ("Point location", "Geometry"),
    ("Hill climbing and simulated annealing", "Geometry"),
    ("Reflections on a rectangle", "Geometry"),
    ("FFT", "Math"),
    ("NTT", "Math"),
    ("Online FFT", "Math"),
    ("Fast Walsh-Hadamard transform", "Math"),
    ("GCD convolution", "Math"),
    ("LCM convolution", "Math"),
    ("Generating functions", "Math"),
    ("Cyclotomic polynomials", "Math"),
    ("Polynomial inverse", "Math"),
    ("Polynomial division", "Math"),
    ("Polynomial log", "Math"),
    ("Polynomial exp", "Math"),
    ("Polynomial power", "Math"),
    ("Polynomial square root", "Math"),
    ("Polynomial shift", "Math"),
    ("Polynomial composition", "Math"),
    ("Resultant and half-GCD", "Math"),
    ("Multipoint evaluation", "Math"),
    ("Chirp Z transform", "Math"),
    ("Lagrange interpolation", "Math"),
    ("Shift of sampling points", "Math"),
    ("Polynomials in binomial basis", "Math"),
    ("Polynomial roots modulo p", "Math"),
    ("Schwartz-Zippel lemma", "Math"),
    ("Lagrange inversion", "Math"),
    ("Matrix exponentiation", "Math"),
    ("Permanent", "Math"),
    ("Hafnian", "Math"),
    ("Freivalds' algorithm", "Math"),
    ("Vandermonde matrix", "Math"),
    ("Linear recurrences", "Math"),
    ("Kitamasa method", "Math"),
    ("Berlekamp-Massey", "Math"),
    ("Linear recurrences with polynomial coefficients", "Math"),
    ("Linear recurrences on matrices", "Math"),
    ("Generating function of a linear recurrence", "Math"),
    ("Reeds-Sloane algorithm", "Math"),
    ("Gaussian elimination", "Math"),
    ("Determinant", "Math"),
    ("Matrix inverse", "Math"),
    ("XOR basis", "Math"),
    ("Gaussian elimination modulo 2", "Math"),
    ("Determinant modulo composite", "Math"),
    ("Characteristic polynomial", "Math"),
    ("Cauchy-Binet formula", "Math"),
    ("Matrix inverse modulo 2", "Math"),
    ("Reduced XOR basis", "Math"),
    ("Lexicographically largest XOR basis", "Math"),
    ("XOR basis with deletions", "Math"),
    ("q-binomial coefficients", "Math"),
    ("Inequalities", "Math"),
    ("Faulhaber's formula", "Math"),
    ("Gauss's Eureka theorem", "Math"),
    ("Calculus", "Math"),
    ("Line integrals", "Math"),
    ("Polynomial real roots", "Math"),
    ("Probability and expected value", "Math"),
    ("Expected value of powers", "Math"),
    ("Slime trick", "Math"),
    ("Martingales", "Math"),
    ("Lagrange multipliers", "Math"),
    ("Linear programming", "Math"),
    ("LP duality", "Math"),
    ("Fractional programming (Dinkelbach)", "Math"),
    ("Continued fractions", "Math"),
    ("Finite field arithmetic", "Math"),
];

/// Upsert every seed entry and the default filter.
///
/// # Errors
///
/// `Error::Db` if a statement fails, e.g. a topic names an unknown category.
pub fn run(conn: &Connection) -> Result<()> {
    seed_platforms(conn)?;
    seed_categories(conn)?;
    seed_topics(conn)?;
    seed_default_filter(conn)?;
    Ok(())
}

fn seed_platforms(conn: &Connection) -> Result<()> {
    // The WHERE clause skips the write when nothing changed.
    let mut st = conn.prepare(
        "INSERT INTO platform (name, color) VALUES (?1, ?2)
         ON CONFLICT(name) DO UPDATE SET color = excluded.color
         WHERE color IS NOT excluded.color",
    )?;
    for &(name, color) in PLATFORMS {
        st.execute(params![name, color])?;
    }
    Ok(())
}

fn seed_categories(conn: &Connection) -> Result<()> {
    let mut st = conn.prepare(
        "INSERT INTO category (name, icon) VALUES (?1, ?2)
         ON CONFLICT(name) DO UPDATE SET icon = excluded.icon
         WHERE icon IS NOT excluded.icon",
    )?;
    for &(name, icon) in CATEGORIES {
        st.execute(params![name, icon])?;
    }
    Ok(())
}

fn seed_topics(conn: &Connection) -> Result<()> {
    // Topics name their category; the id is looked up here. An unknown
    // name makes query_row fail (no rows), so a typo is an error, not a skip.
    let mut find = conn.prepare("SELECT id FROM category WHERE name = ?1")?;
    let mut upsert = conn.prepare(
        "INSERT INTO topic (name, category_id) VALUES (?1, ?2)
         ON CONFLICT(name) DO UPDATE SET category_id = excluded.category_id
         WHERE category_id IS NOT excluded.category_id",
    )?;
    for &(name, category) in TOPICS {
        let category_id: Id<Category> = find.query_row([category], |row| row.get(0))?;
        upsert.execute(params![name, category_id])?;
    }
    Ok(())
}

fn seed_default_filter(conn: &Connection) -> Result<()> {
    // Created only if no default exists. Never updated afterwards: its
    // status and selections are user state, not seed data.
    conn.execute(
        "INSERT INTO saved_filter (name, is_default, status)
         SELECT 'Default', 1, 0
         WHERE NOT EXISTS (SELECT 1 FROM saved_filter WHERE is_default = 1)",
        [],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    /// Run a query that returns one integer (SQLite integers are i64).
    fn count(conn: &Connection, sql: &str) -> usize {
        let n: i64 = conn.query_row(sql, [], |row| row.get(0)).unwrap();
        usize::try_from(n).unwrap()
    }

    #[test]
    fn every_topic_names_a_known_category() {
        for &(topic, category) in TOPICS {
            assert!(
                CATEGORIES.iter().any(|&(name, _)| name == category),
                "topic {topic:?}: unknown category {category:?}"
            );
        }
    }

    #[test]
    fn seeds_everything_once() {
        // Equal counts also catch a name repeated in an array (the second
        // line would update the first row instead of adding one).
        let conn = open_in_memory().unwrap();
        assert_eq!(
            count(&conn, "SELECT count(*) FROM platform"),
            PLATFORMS.len()
        );
        assert_eq!(
            count(&conn, "SELECT count(*) FROM category"),
            CATEGORIES.len()
        );
        assert_eq!(count(&conn, "SELECT count(*) FROM topic"), TOPICS.len());
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM saved_filter WHERE is_default = 1"
            ),
            1
        );
    }

    #[test]
    fn second_run_writes_nothing() {
        let conn = open_in_memory().unwrap();
        let before = conn.total_changes();
        run(&conn).unwrap();
        assert_eq!(conn.total_changes(), before);
    }

    #[test]
    fn changed_value_updates_the_same_row() {
        let conn = open_in_memory().unwrap();
        let (name, color) = PLATFORMS[0];
        let id_before: i64 = conn
            .query_row("SELECT id FROM platform WHERE name = ?1", [name], |r| {
                r.get(0)
            })
            .unwrap();
        conn.execute("UPDATE platform SET color = 0 WHERE name = ?1", [name])
            .unwrap();

        run(&conn).unwrap();

        let (id, stored): (i64, u32) = conn
            .query_row(
                "SELECT id, color FROM platform WHERE name = ?1",
                [name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(stored, color);
        assert_eq!(id, id_before);
    }

    #[test]
    fn default_filter_is_user_state() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "UPDATE saved_filter SET status = 2 WHERE is_default = 1",
            [],
        )
        .unwrap();

        run(&conn).unwrap();

        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM saved_filter WHERE is_default = 1"
            ),
            1
        );
        assert_eq!(
            count(
                &conn,
                "SELECT status FROM saved_filter WHERE is_default = 1"
            ),
            2
        );
    }
}
