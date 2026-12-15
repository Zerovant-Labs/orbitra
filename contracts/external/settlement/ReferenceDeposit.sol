// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

contract ReferenceDeposit {
    error Unavailable();

    function deposit(bytes32, address, uint256) external pure { revert Unavailable(); }
    function withdraw(bytes32) external pure { revert Unavailable(); }
}
