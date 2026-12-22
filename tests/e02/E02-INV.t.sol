// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

import {OrbitraVault} from "../../contracts/external/settlement/OrbitraVault.sol";
import {ReferenceDeposit} from "../../contracts/external/settlement/ReferenceDeposit.sol";

interface VmFuzz {
    function warp(uint256) external;
    function prank(address) external;
    function assume(bool) external pure;
    function expectRevert(bytes calldata) external;
    function mockCall(address, bytes calldata, bytes calldata) external;
    function computeCreateAddress(address, uint256) external pure returns (address);
    function getNonce(address) external view returns (uint64);
}

VmFuzz constant VMF = VmFuzz(0x7109709ECfa91a80626fF3989D68f67F5b1DD12D);
bytes32 constant MESSENGER = bytes32(uint256(0x1111));
bytes32 constant TREASURY = bytes32(uint256(0x2222));
bytes32 constant SOURCE_TOKEN = bytes32(uint256(0x3333));

/// ERC-20 double whose failures can be switched on: fee on mint or transfer, false returns, transfer hook.
contract FaultyToken {
    enum Fault {
        None,
        FeeOnMint,
        FeeOnTransfer,
        FalseOnTransfer,
        FalseOnTransferFrom,
        FalseOnApprove
    }

    Fault public fault;
    address public hook;
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;

    function setFault(Fault f) external {
        fault = f;
    }

    function setHook(address h) external {
        hook = h;
    }

    function mint(address to, uint256 amount) external {
        balanceOf[to] += fault == Fault.FeeOnMint ? amount - 1 : amount;
    }

    function approve(address spender, uint256 amount) external returns (bool) {
        if (fault == Fault.FalseOnApprove) return false;
        allowance[msg.sender][spender] = amount;
        return true;
    }

    function transfer(address to, uint256 amount) external returns (bool) {
        if (fault == Fault.FalseOnTransfer) return false;
        _move(msg.sender, to, amount);
        return true;
    }

    function transferFrom(address from, address to, uint256 amount) external returns (bool) {
        if (fault == Fault.FalseOnTransferFrom) return false;
        allowance[from][msg.sender] -= amount;
        _move(from, to, amount);
        return true;
    }

    function _move(address from, address to, uint256 amount) private {
        balanceOf[from] -= amount;
        balanceOf[to] += fault == Fault.FeeOnTransfer ? amount - 1 : amount;
        if (hook != address(0)) ReentrantBeneficiary(hook).onToken();
    }
}

/// Mints without any replay guard of its own, so replay protection must come from the vault.
contract OpenTransmitter {
    FaultyToken private immutable token;

    constructor(FaultyToken token_) {
        token = token_;
    }

    function receiveMessage(bytes calldata m, bytes calldata) external returns (bool) {
        token.mint(
            address(uint160(uint256(bytes32(m[184:216])))), uint256(bytes32(m[216:248])) - uint256(bytes32(m[312:344]))
        );
        return true;
    }
}

/// Beneficiary that re-enters every exit while the token is moving.
contract ReentrantBeneficiary {
    OrbitraVault private vault;
    ReferenceDeposit private ref;
    bytes32 private digest;
    uint256 public attempts;
    uint256 public reentered;

    function arm(OrbitraVault v, ReferenceDeposit r, bytes32 d) external {
        (vault, ref, digest) = (v, r, d);
    }

    function execute(uint32 attempt) external {
        vault.execute(digest, attempt);
    }

    function reclaim() external {
        vault.reclaim(digest);
    }

    function withdraw() external {
        ref.withdraw(digest);
    }

    function onToken() external {
        attempts++;
        (,,,, uint32 last,) = vault.claims(digest);
        try vault.execute(digest, last + 1) {
            reentered++;
        } catch {}
        try vault.reclaim(digest) {
            reentered++;
        } catch {}
        try ref.withdraw(digest) {
            reentered++;
        } catch {}
    }
}

/// Destination that reports success without honouring the deposit.
contract LyingDeposit {
    address public token;
    address public vault;
    uint8 public mode;
    address private who;
    uint256 private net;

    constructor(address token_, address vault_) {
        (token, vault) = (token_, vault_);
    }

    function setMode(uint8 m) external {
        mode = m;
    }

    function deposit(bytes32, address beneficiary, uint256 net_) external {
        (who, net) = (beneficiary, net_);
        // mode 0 takes nothing and leaves the allowance open; mode 1 burns the allowance to itself, taking nothing.
        if (mode == 0) return;
        if (mode == 1) {
            FaultyToken(token).transferFrom(vault, vault, net_);
            return;
        }
        FaultyToken(token).transferFrom(vault, address(this), net_);
    }

    function credits(bytes32) external view returns (address, uint256, bool) {
        return (mode == 2 ? address(this) : who, mode == 3 ? net - 1 : net, mode == 4);
    }
}

abstract contract VaultFixture {
    uint256 internal constant CAPACITY = 1_500_000;
    uint256 internal constant START = 1_700_000_000;
    FaultyToken internal token;
    OpenTransmitter internal transmitter;
    ReferenceDeposit internal ref;
    OrbitraVault internal vault;

    function _deploy() internal {
        VMF.warp(START);
        token = new FaultyToken();
        transmitter = new OpenTransmitter(token);
        address predicted = VMF.computeCreateAddress(address(this), VMF.getNonce(address(this)) + 1);
        ref = new ReferenceDeposit(address(token), predicted, CAPACITY);
        vault = _vault(address(ref));
    }

    function _vault(address ref_) internal returns (OrbitraVault) {
        return new OrbitraVault(address(transmitter), address(token), MESSENGER, TREASURY, SOURCE_TOKEN, ref_);
    }

    function _message(
        OrbitraVault v,
        bytes32 nonce,
        bytes32 digest,
        address beneficiary,
        uint256 amount,
        uint256 maxFee,
        uint256 fee,
        uint128 minimum
    ) internal view returns (bytes memory) {
        bytes32 self = bytes32(uint256(uint160(address(v))));
        bytes memory body = abi.encodePacked(uint32(1), SOURCE_TOKEN, self, amount, TREASURY, maxFee, fee, uint256(0));
        bytes memory hook = abi.encodePacked(bytes4("ORB1"), digest, beneficiary, v.referenceDeposit(), minimum);
        return abi.encodePacked(_header(nonce, self), body, hook);
    }

    function _header(bytes32 nonce, bytes32 self) private pure returns (bytes memory) {
        return abi.encodePacked(
            uint32(1), uint32(27), uint32(0), nonce, MESSENGER, bytes32(uint256(1)), self, uint32(2000), uint32(2000)
        );
    }

    function _err(uint16 code) internal pure returns (bytes memory) {
        return abi.encodeWithSelector(OrbitraVault.Orbitra.selector, code);
    }
}

contract VaultFuzzTest is VaultFixture {
    bytes32 private constant D = keccak256("digest");
    bytes32 private constant N = keccak256("nonce");
    address private constant ALICE = address(0xA11CE);

    function setUp() public {
        _deploy();
    }

    function _fund(uint256 net) private {
        vault.receiveCctp(_message(vault, N, D, ALICE, net, 0, 0, 1), hex"01");
    }

    function _state() private view returns (uint8 s) {
        (,,,,, s) = vault.claims(D);
    }

    function testFuzzCreditEqualsReceived(uint96 amount, uint96 maxFee, uint96 fee, uint96 minimum, uint96 donated)
        external
    {
        // Half the runs use a fee below the amount so that both outcomes are exercised.
        if (fee % 2 == 0 && amount != 0) {
            fee = fee % amount;
            maxFee = fee;
            minimum = uint96(uint256(minimum) % (uint256(amount) - fee + 1));
        }
        token.mint(address(vault), donated);
        bool valid = amount > fee && fee <= maxFee && minimum != 0 && uint256(amount) - fee >= minimum;
        try vault.receiveCctp(_message(vault, N, D, ALICE, amount, maxFee, fee, minimum), hex"01") {
            require(valid, "invalid amounts credited");
            (address b,, uint256 net,,, uint8 s) = vault.claims(D);
            require(b == ALICE && s == 1 && net == uint256(amount) - fee, "wrong claim");
            require(token.balanceOf(address(vault)) == uint256(donated) + net, "credit differs from receipt");
        } catch {
            require(!valid, "valid amounts rejected");
            require(_state() == 0 && !vault.usedNonce(N) && !vault.usedDigest(D), "rejected message left state");
        }
    }

    function testFuzzAnyOtherLengthRejected(uint16 rawLength) external {
        uint256 length = uint256(rawLength) % 1024;
        VMF.assume(length != 468);
        bytes memory good = _message(vault, N, D, ALICE, 1e6, 0, 0, 1);
        bytes memory bad = new bytes(length);
        for (uint256 i; i < length && i < good.length; i++) {
            bad[i] = good[i];
        }
        VMF.expectRevert(_err(12));
        vault.receiveCctp(bad, hex"01");
        VMF.expectRevert(_err(12));
        vault.receiveCctp(good, "");
    }

    /// Every bit of a field that is pinned by configuration must be checked.
    function testFuzzPinnedBytesCannotChange(uint256 position, uint8 flip) external {
        VMF.assume(flip != 0);
        // start, end pairs: version and domains, sender, caller, body version to mint recipient, treasury, magic, action.
        uint16[14] memory r = [0, 12, 44, 76, 108, 140, 148, 216, 248, 280, 376, 380, 432, 452];
        uint256 total;
        for (uint256 i; i < 14; i += 2) {
            total += r[i + 1] - r[i];
        }
        position %= total;
        for (uint256 i; i < 14; i += 2) {
            uint256 size = r[i + 1] - r[i];
            if (position < size) {
                position += r[i];
                break;
            }
            position -= size;
        }
        bytes memory m = _message(vault, N, D, ALICE, 1e6, 0, 0, 1);
        m[position] ^= bytes1(flip);
        (bool ok,) = address(vault).call(abi.encodeCall(vault.receiveCctp, (m, hex"01")));
        require(!ok, "changed pinned byte accepted");
        require(token.balanceOf(address(vault)) == 0, "changed pinned byte minted");
    }

    function testFuzzTimeoutBoundary(uint32 rawElapsed, bool reclaimFirst) external {
        uint256 elapsed = uint256(rawElapsed) % (3 * 86400);
        _timeout(elapsed, reclaimFirst);
    }

    function testRaceAtExactTimeout() external {
        _timeout(86399, true);
        _deploy();
        _timeout(86400, true);
        _deploy();
        _timeout(86400, false);
    }

    function _timeout(uint256 elapsed, bool reclaimFirst) private {
        _fund(1e6);
        VMF.warp(START + elapsed);
        bool due = elapsed >= 86400;
        require(_state() == (due ? 2 : 1), "wrong effective state");
        if (reclaimFirst) {
            VMF.prank(ALICE);
            (bool ok,) = address(vault).call(abi.encodeCall(vault.reclaim, (D)));
            require(ok == due, "reclaim at wrong time");
        }
        VMF.prank(ALICE);
        (bool executed,) = address(vault).call(abi.encodeCall(vault.execute, (D, 1)));
        require(executed == !(reclaimFirst && due), "execute and reclaim both paid");
        VMF.warp(START + 10 * 86400);
        VMF.prank(ALICE);
        VMF.expectRevert(_err(13));
        vault.reclaim(D);
        require(token.balanceOf(ALICE) + token.balanceOf(address(ref)) == 1e6, "paid other than once");
        require(token.balanceOf(address(vault)) == 0, "funds left behind");
    }

    function testFuzzOnlyBeneficiaryActs(address caller) external {
        VMF.assume(caller != ALICE);
        _fund(1e6);
        VMF.warp(START + 86400);
        VMF.prank(caller);
        VMF.expectRevert(_err(1));
        vault.reclaim(D);
        VMF.prank(caller);
        VMF.expectRevert(_err(1));
        vault.execute(D, 1);
        VMF.prank(ALICE);
        vault.execute(D, 1);
        VMF.prank(caller);
        VMF.expectRevert(_err(1));
        ref.withdraw(D);
    }

    function testFuzzCapacityRejectionKeepsClaim(uint96 rawNet) external {
        uint256 net = uint256(rawNet) + 1;
        _fund(net);
        VMF.prank(ALICE);
        vault.execute(D, 1);
        require(token.allowance(address(vault), address(ref)) == 0, "allowance left open");
        bool rejected = net > CAPACITY;
        require(_state() == (rejected ? 2 : 3), "wrong state");
        require(token.balanceOf(address(vault)) == (rejected ? net : 0), "wrong vault balance");
        if (rejected) {
            VMF.prank(ALICE);
            vault.reclaim(D);
            require(token.balanceOf(ALICE) == net, "rejected claim not reclaimable");
        }
    }

    function testFuzzFaultyTokenNeverMovesState(uint8 rawFault, uint96 rawNet) external {
        FaultyToken.Fault f = FaultyToken.Fault(uint256(rawFault) % 6);
        _checkFault(f, uint256(rawNet) % CAPACITY + 1);
    }

    function testEachTokenFault() external {
        for (uint256 i; i < 6; i++) {
            _deploy();
            _checkFault(FaultyToken.Fault(i), 1e6);
        }
    }

    /// Each fault either leaves everything as it was or, where the call does not touch it, pays exactly.
    function _checkFault(FaultyToken.Fault f, uint256 net) private {
        bytes memory m = _message(vault, N, D, ALICE, net, 0, 0, 1);
        token.setFault(f);
        (bool ok,) = address(vault).call(abi.encodeCall(vault.receiveCctp, (m, hex"01")));
        require(ok == (f != FaultyToken.Fault.FeeOnMint), "wrong receive result");
        if (!ok) {
            require(_state() == 0 && !vault.usedNonce(N), "failed receive left state");
            token.setFault(FaultyToken.Fault.None);
            vault.receiveCctp(m, hex"01");
            token.setFault(f);
        }

        VMF.prank(ALICE);
        (ok,) = address(vault).call(abi.encodeCall(vault.execute, (D, 1)));
        bool executeSafe =
            f == FaultyToken.Fault.None || f == FaultyToken.Fault.FeeOnMint || f == FaultyToken.Fault.FalseOnTransfer;
        require(ok == executeSafe, "wrong execute result");
        if (!ok) {
            require(_state() == 1 && token.balanceOf(address(vault)) == net, "failed execute left state");
            VMF.warp(START + 86400);
            VMF.prank(ALICE);
            (ok,) = address(vault).call(abi.encodeCall(vault.reclaim, (D)));
            require(ok == (f != FaultyToken.Fault.FeeOnTransfer), "wrong reclaim result");
            token.setFault(FaultyToken.Fault.None);
            if (!ok) {
                VMF.prank(ALICE);
                vault.reclaim(D);
            }
        } else {
            VMF.prank(ALICE);
            (ok,) = address(ref).call(abi.encodeCall(ref.withdraw, (D)));
            require(ok == (f != FaultyToken.Fault.FalseOnTransfer), "wrong withdraw result");
            token.setFault(FaultyToken.Fault.None);
            if (!ok) {
                VMF.prank(ALICE);
                ref.withdraw(D);
            }
        }
        require(token.balanceOf(ALICE) == net, "funds stuck after token recovers");
    }

    function testReclaimAndWithdrawRejectFalseAndFee() external {
        FaultyToken.Fault[2] memory faults = [FaultyToken.Fault.FalseOnTransfer, FaultyToken.Fault.FeeOnTransfer];
        for (uint256 i; i < 2; i++) {
            _deploy();
            _fund(1e6);
            VMF.warp(START + 86400);
            token.setFault(faults[i]);
            VMF.prank(ALICE);
            VMF.expectRevert(_err(6));
            vault.reclaim(D);
            require(_state() == 2 && token.balanceOf(address(vault)) == 1e6, "failed reclaim closed claim");
            token.setFault(FaultyToken.Fault.None);
            VMF.prank(ALICE);
            vault.execute(D, 1);
            token.setFault(faults[i]);
            VMF.prank(ALICE);
            VMF.expectRevert(_err(6));
            ref.withdraw(D);
            (,, bool withdrawn) = ref.credits(D);
            require(!withdrawn, "failed withdraw closed credit");
        }
    }

    function testTokenHookCannotReenter() external {
        for (uint256 path; path < 2; path++) {
            _deploy();
            ReentrantBeneficiary evil = new ReentrantBeneficiary();
            evil.arm(vault, ref, D);
            vault.receiveCctp(_message(vault, N, D, address(evil), 1e6, 0, 0, 1), hex"01");
            // A second claim gives the vault funds that a double payout could take.
            vault.receiveCctp(_message(vault, keccak256("n2"), keccak256("d2"), ALICE, 1e6, 0, 0, 1), hex"01");
            VMF.warp(START + 86400);
            token.setHook(address(evil));
            if (path == 0) {
                evil.reclaim();
            } else {
                evil.execute(1);
                evil.withdraw();
            }
            require(evil.attempts() == path + 1 && evil.reentered() == 0, "re-entry succeeded");
            require(token.balanceOf(address(evil)) == 1e6, "paid other than once");
            require(token.balanceOf(address(vault)) == 1e6, "other claim was touched");
        }
    }

    function testDestinationThatLiesIsRejected() external {
        address predicted = VMF.computeCreateAddress(address(this), VMF.getNonce(address(this)) + 1);
        LyingDeposit liar = new LyingDeposit(address(token), predicted);
        OrbitraVault v = _vault(address(liar));
        v.receiveCctp(_message(v, N, D, ALICE, 1e6, 0, 0, 1), hex"01");
        for (uint8 mode; mode < 5; mode++) {
            liar.setMode(mode);
            VMF.prank(ALICE);
            VMF.expectRevert(_err(mode < 2 ? 6 : 12));
            v.execute(D, 1);
        }
        liar.setMode(5);
        VMF.prank(ALICE);
        v.execute(D, 1);
        (,,,,, uint8 s) = v.claims(D);
        require(s == 3, "honest deposit rejected");
    }

    function testFeeAboveAmountRejectedWithAmountError() external {
        bytes memory m = _message(vault, N, D, ALICE, 5, 6, 6, 1);
        VMF.expectRevert(_err(6));
        vault.receiveCctp(m, hex"01");
    }

    function testLeftoverAllowanceBlocksSpend() external {
        _fund(1e6);
        VMF.mockCall(
            address(token),
            abi.encodeWithSignature("allowance(address,address)", address(vault), address(ref)),
            abi.encode(uint256(1))
        );
        VMF.prank(ALICE);
        VMF.expectRevert(_err(6));
        vault.execute(D, 1);
    }

    function testFuzzReferenceDepositCreditsOnce(uint96 rawNet, bytes32 digest) external {
        uint256 net = uint256(rawNet) % CAPACITY + 1;
        VMF.assume(digest != bytes32(0));
        ReferenceDeposit own = new ReferenceDeposit(address(token), address(this), CAPACITY);
        token.mint(address(this), 2 * net);
        token.approve(address(own), 2 * net);
        own.deposit(digest, ALICE, net);
        VMF.expectRevert(_err(9));
        own.deposit(digest, address(0xB0B), net);
        VMF.expectRevert(_err(15));
        own.deposit(keccak256(abi.encode(digest)), ALICE, CAPACITY + 1);
        token.mint(address(own), net);
        VMF.prank(ALICE);
        own.withdraw(digest);
        VMF.prank(ALICE);
        VMF.expectRevert(_err(9));
        own.withdraw(digest);
        require(token.balanceOf(ALICE) == net, "credit paid other than once");
    }
}

/// Random actor over small pools of digests, nonces and callers, so replays and races are frequent.
contract VaultHandler is VaultFixture {
    uint256 public constant POOL = 6;
    uint256 public donated;
    bool public violated;
    uint256[5] public hits;
    mapping(uint256 => address) public boundTo;
    mapping(uint256 => uint256) public netOf;
    mapping(uint256 => uint256) public digestCredits;
    mapping(uint256 => uint256) public nonceCredits;
    mapping(uint256 => uint256) public executed;
    mapping(uint256 => uint256) public reclaimed;
    mapping(uint256 => uint256) public withdrawn;
    uint256 private clock = START;

    constructor() {
        _deploy();
    }

    function digestOf(uint256 i) public pure returns (bytes32) {
        return keccak256(abi.encode("digest", i));
    }

    function actor(uint256 i) public pure returns (address) {
        return address(uint160(0x1000 + i % 4));
    }

    function parts() external view returns (FaultyToken, ReferenceDeposit, OrbitraVault) {
        return (token, ref, vault);
    }

    function receiveMessage(uint256 d, uint256 n, uint256 who, uint256 amount, uint256 fee) external {
        (d, n) = (d % POOL, n % POOL);
        // Actor 3 is never a beneficiary.
        who %= 3;
        amount = amount % (2 * CAPACITY) + 1;
        fee %= amount;
        bytes memory m = _message(
            vault, keccak256(abi.encode("nonce", n)), digestOf(d), actor(who), amount, fee, fee, uint128(amount - fee)
        );
        VMF.warp(clock);
        try vault.receiveCctp(m, hex"01") {
            digestCredits[d]++;
            nonceCredits[n]++;
            boundTo[d] = actor(who);
            netOf[d] = amount - fee;
            hits[0]++;
        } catch {}
    }

    function execute(uint256 d, uint256 who, bool wrongAttempt) external {
        d %= POOL;
        (,,,, uint32 last,) = vault.claims(digestOf(d));
        VMF.warp(clock);
        VMF.prank(actor(who));
        try vault.execute(digestOf(d), last + (wrongAttempt ? 2 : 1)) {
            (,,,,, uint8 s) = vault.claims(digestOf(d));
            if (s == 3) executed[d]++;
            if (actor(who) != boundTo[d] || wrongAttempt) violated = true;
            hits[s == 3 ? 1 : 2]++;
        } catch {}
    }

    function reclaim(uint256 d, uint256 who) external {
        d %= POOL;
        VMF.warp(clock);
        VMF.prank(actor(who));
        try vault.reclaim(digestOf(d)) {
            reclaimed[d]++;
            if (actor(who) != boundTo[d]) violated = true;
            hits[3]++;
        } catch {}
    }

    function withdraw(uint256 d, uint256 who) external {
        d %= POOL;
        VMF.prank(actor(who));
        try ref.withdraw(digestOf(d)) {
            withdrawn[d]++;
            if (actor(who) != boundTo[d]) violated = true;
            hits[4]++;
        } catch {}
    }

    function advance(uint256 d, uint256 choice) external {
        (,,, uint64 fundedAt,,) = vault.claims(digestOf(d % POOL));
        uint256 target = uint256(fundedAt) + 86399 + choice % 3;
        clock = fundedAt != 0 && target > clock ? target : clock + choice % 40_000;
    }

    function donate(uint256 amount) external {
        // Measured, because a fee fault can shorten the donation.
        uint256 held = token.balanceOf(address(vault));
        token.mint(address(vault), amount % 1e6 + 1);
        donated += token.balanceOf(address(vault)) - held;
    }

    function setFault(uint256 f) external {
        // Faults are on for a minority of the time so that claims still progress.
        token.setFault(f % 12 < 6 ? FaultyToken.Fault(f % 6) : FaultyToken.Fault.None);
    }
}

contract VaultInvariantTest {
    VaultHandler private h;
    FaultyToken private token;
    ReferenceDeposit private ref;
    OrbitraVault private vault;

    function setUp() public {
        h = new VaultHandler();
        (token, ref, vault) = h.parts();
    }

    function targetContracts() external view returns (address[] memory t) {
        t = new address[](1);
        t[0] = address(h);
    }

    /// forge-config: default.invariant.runs = 256
    /// forge-config: default.invariant.depth = 120
    function invariant_moneyRules() external view {
        uint256 open;
        uint256 atReference;
        uint256[4] memory paid;
        for (uint256 d; d < h.POOL(); d++) {
            (address b,, uint256 net,,, uint8 s) = vault.claims(h.digestOf(d));
            require(h.digestCredits(d) <= 1 && h.nonceCredits(d) <= 1, "message credited twice");
            require(b == h.boundTo(d) && net == h.netOf(d), "claim changed after funding");
            uint256 ends = h.executed(d) + h.reclaimed(d);
            require(ends <= 1, "claim ended twice");
            require((s >= 3) == (ends == 1), "claim state disagrees with outcome");
            require(h.withdrawn(d) <= h.executed(d), "credit withdrawn without one deposit");
            if (s == 1 || s == 2) open += net;
            atReference += (h.executed(d) - h.withdrawn(d)) * net;
            for (uint256 a; a < 4; a++) {
                if (h.actor(a) == b) paid[a] += (h.reclaimed(d) + h.withdrawn(d)) * net;
            }
        }
        require(!h.violated(), "unbound caller or wrong attempt succeeded");
        require(token.balanceOf(address(vault)) == open + h.donated(), "vault does not cover open claims");
        require(token.balanceOf(address(ref)) == atReference, "reference does not cover credits");
        require(token.allowance(address(vault), address(ref)) == 0, "allowance left open");
        for (uint256 a; a < 4; a++) {
            require(token.balanceOf(h.actor(a)) == paid[a], "payout to wrong account or amount");
        }
    }

    /// The handler can reach every outcome, so the invariant is not vacuous.
    function testHandlerReachesEveryOutcome() external {
        h.receiveMessage(0, 0, 0, 999_999, 0);
        h.receiveMessage(1, 1, 1, 2_000_000, 0);
        h.receiveMessage(2, 2, 2, 999_999, 0);
        h.execute(0, 0, false);
        h.withdraw(0, 0);
        h.execute(1, 1, false);
        h.advance(2, 1);
        h.reclaim(2, 2);
        for (uint256 i; i < 5; i++) {
            require(h.hits(i) != 0, "outcome not reached");
        }
        this.invariant_moneyRules();
    }
}
