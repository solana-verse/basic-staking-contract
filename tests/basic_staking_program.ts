import * as anchor from "@coral-xyz/anchor";
import { Program } from "@coral-xyz/anchor";
import { BasicStakingProgram } from "../target/types/basic_staking_program";
import { expect } from "chai";
import { BN } from "bn.js";

// Helper function to introduce a delay for testing time-based logic
const sleep = (ms: number) => new Promise((res) => setTimeout(res, ms));

describe("basic_staking_program", () => {
  // Configure the client to use the local cluster.
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);

  const program = anchor.workspace
    .BasicStakingProgram as Program<BasicStakingProgram>;
  const user = provider.wallet as anchor.Wallet;

  // const user = anchor.web3.Keypair.generate();
  console.log(`Testing with new user wallet: ${user.publicKey.toBase58()}`);

  // Derive the PDA for the user's stake data account.
  const [stakeDataPda] = anchor.web3.PublicKey.findProgramAddressSync(
    [Buffer.from("stake"), user.publicKey.toBuffer()],
    program.programId
  );

  // Derive the PDA for the vault account that holds the SOL.
  const [vaultPda] = anchor.web3.PublicKey.findProgramAddressSync(
    [Buffer.from("vault"), user.publicKey.toBuffer()],
    program.programId
  );

  const LAMPORTS_PER_SOL = anchor.web3.LAMPORTS_PER_SOL;
  let initialStakeAmount: anchor.BN;

  // Run this once before all tests to initialize the accounts
  before(async () => {
    try {
      await program.methods
        .initialize()
        .accounts({
          stake_data: stakeDataPda,
          vault: vaultPda,
          user: user.publicKey,
        })
        .rpc();
    } catch (error) {
      // If accounts are already initialized from a previous test run, we can ignore the error.
      if (error.toString().includes("already in use")) {
        console.log("Accounts already initialized for this user.");
      } else {
        throw error;
      }
    }
  });

  it("✅ Verifies initial state after initialization", async () => {
    const stakeData = await program.account.stakeData.fetch(stakeDataPda);
    expect(stakeData.staker.equals(user.publicKey)).to.be.true;
    expect(stakeData.amount.toNumber()).to.equal(0);
    expect(stakeData.totalPoints.toNumber()).to.equal(0);
    expect(stakeData.stakeBump).to.be.a("number");
    expect(stakeData.vaultBump).to.be.a("number");
  });

  it("💰 Stakes 1 SOL", async () => {
    const stakeAmount = new BN(1 * LAMPORTS_PER_SOL);
    initialStakeAmount = stakeAmount;

    await program.methods
      .stake(stakeAmount)
      .accounts({
        stake_data: stakeDataPda,
        vault: vaultPda,
        user: user.publicKey,
      })
      .rpc();

    const stakeData = await program.account.stakeData.fetch(stakeDataPda);
    const vaultBalance = await provider.connection.getBalance(vaultPda);

    // Assert that the state amount and vault balance are correctly updated.
    expect(stakeData.amount.toString()).to.equal(stakeAmount.toString());
    expect(vaultBalance.toString()).to.equal(stakeAmount.toString());
  });

  it("📈 Accrues and checks points over time", async () => {
    console.log("    Waiting for 3 seconds to accrue points...");
    await sleep(3000);

    await program.methods
      .checkPoints()
      .accounts({ stake_data: stakeDataPda, user: user.publicKey })
      .rpc();

    const stakeData = await program.account.stakeData.fetch(stakeDataPda);

    // Assert that points have been earned.
    expect(stakeData.totalPoints.toNumber()).to.be.greaterThan(0);
    console.log(`    Points accrued: ${stakeData.totalPoints.toNumber()}`);
  });

  it("🎉 Claims accrued points", async () => {
    // Ensure there are points to claim
    const pointsBefore = (await program.account.stakeData.fetch(stakeDataPda))
      .totalPoints;
    expect(pointsBefore.toNumber()).to.be.greaterThan(0);

    await program.methods
      .claimPoints()
      .accounts({ stake_data: stakeDataPda, user: user.publicKey })
      .rpc();

    const stakeDataAfter = await program.account.stakeData.fetch(stakeDataPda);

    // Assert that the points have been reset to zero.
    expect(stakeDataAfter.totalPoints.toNumber()).to.equal(0);
  });

  it("💸 Unstakes 0.5 SOL", async () => {
    const unstakeAmount = new BN(0.5 * LAMPORTS_PER_SOL);
    const expectedRemaining = initialStakeAmount.sub(unstakeAmount);

    await program.methods
      .unstake(unstakeAmount)
      .accounts({
        stake_data: stakeDataPda,
        vault: vaultPda,
        user: user.publicKey,
      })
      .rpc();

    const stakeData = await program.account.stakeData.fetch(stakeDataPda);
    const vaultBalance = await provider.connection.getBalance(vaultPda);

    // Assert the remaining amount is correct in both state and vault.
    expect(stakeData.amount.toString()).to.equal(expectedRemaining.toString());
    expect(vaultBalance.toString()).to.equal(expectedRemaining.toString());
  });

  it("❌ Fails to unstake more than the available balance", async () => {
    const excessiveAmount = new BN(100 * LAMPORTS_PER_SOL); // Try to unstake 100 SOL

    try {
      await program.methods
        .unstake(excessiveAmount)
        .accounts({
          stake_data: stakeDataPda,
          vault: vaultPda,
          user: user.publicKey,
        })
        .rpc();
      // If the transaction succeeds, the test should fail.
      expect.fail("Transaction should have failed but it succeeded.");
    } catch (err) {
      // Assert that the error is the expected custom program error.
      expect(err.error.errorMessage).to.include(
        "You have not staked this much SOL."
      );
      expect(err.error.errorCode.code).to.equal("NotEnoughSol");
    }
  });

  it("✅ Unstakes the remaining balance", async () => {
    // Get the remaining balance to unstake it all
    const remainingAmount = (
      await program.account.stakeData.fetch(stakeDataPda)
    ).amount;
    expect(remainingAmount.toNumber()).to.be.greaterThan(0);

    await program.methods
      .unstake(remainingAmount)
      .accounts({
        stake_data: stakeDataPda,
        vault: vaultPda,
        user: user.publicKey,
      })
      .rpc();

    const stakeData = await program.account.stakeData.fetch(stakeDataPda);
    const vaultBalance = await provider.connection.getBalance(vaultPda);

    // Assert that the staked amount and vault balance are now zero.
    expect(stakeData.amount.toNumber()).to.equal(0);
    expect(vaultBalance).to.equal(0);
  });
});
