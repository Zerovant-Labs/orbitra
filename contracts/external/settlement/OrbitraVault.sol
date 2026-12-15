// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

contract OrbitraVault {
    error Unavailable();

    function receiveCctp(bytes calldata, bytes calldata) external pure { revert Unavailable(); }
    function execute(bytes32, uint32) external pure { revert Unavailable(); }
    function reclaim(bytes32) external pure { revert Unavailable(); }
}
