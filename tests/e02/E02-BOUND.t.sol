// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

import {VaultFixture, VMF} from "./E02-INV.t.sol";

/// Deterministic recovery edges that the other e02 tests reach only by fuzzing, or not at all.
contract VaultRecoveryEdgeTest is VaultFixture {
    bytes32 private constant D = keccak256("digest");
    address private constant ALICE = address(0xA11CE);

    function setUp() public {
        _deploy();
    }

    function _fund(uint256 net) private {
        vault.receiveCctp(_message(vault, keccak256("nonce"), D, ALICE, net, 0, 0, 1), hex"01");
    }

    function _expect13OnRetryAndReclaim(uint32 nextAttempt) private {
        VMF.prank(ALICE);
        VMF.expectRevert(_err(13));
        vault.execute(D, nextAttempt);
        VMF.prank(ALICE);
        VMF.expectRevert(_err(13));
        vault.reclaim(D);
    }

    function testReclaimOneSecondAfterTimeout() external {
        _fund(1e6);
        VMF.warp(START + 86401);
        VMF.prank(ALICE);
        vault.reclaim(D);
        require(token.balanceOf(ALICE) == 1e6, "not paid");
        _expect13OnRetryAndReclaim(1);
    }

    function testNoRetryOrReclaimAfterSpent() external {
        _fund(1e6);
        VMF.prank(ALICE);
        vault.execute(D, 1);
        VMF.warp(START + 86401);
        _expect13OnRetryAndReclaim(2);
        require(token.balanceOf(ALICE) == 0 && token.balanceOf(address(ref)) == 1e6, "paid twice");
    }

    function testNoSecondReclaimAfterRejectionBeforeTimeout() external {
        _fund(CAPACITY + 1);
        VMF.prank(ALICE);
        vault.execute(D, 1);
        VMF.prank(ALICE);
        vault.reclaim(D);
        _expect13OnRetryAndReclaim(2);
        require(token.balanceOf(ALICE) == CAPACITY + 1, "paid other than once");
    }
}
